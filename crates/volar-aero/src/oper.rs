//! AVL's OPER menu text: the run-case header, the variable/constraint
//! table (`CONLST`) and the command list printed before each command
//! (label 800), and the prompt.

use std::path::{Path, PathBuf};
use volar_geom::input::{NoConstraint, constraint_table, control_rows};
use volar_io::avl::AvlFile;
use volar_io::fortran_fmt::fortran_g;

use crate::exec::TrimError;
use crate::listings::Listing;
use crate::obmenu::survey_menu;
use crate::oml::{OML_FILE, oml_surfaces, oml_text};
use crate::operx::{
    OperSolver, alpha_dot_listing, execute, execute_all, follow, last_listing_as, leave_options,
    set_references, symmetry_lines, with_symmetry,
};
use crate::options::{OperOptions, options_menu};
use crate::refmenu::{References, reference_menu};
use crate::trimmenu::{TrimContext, TrimKind, trim_menu};
use volar_dyn::parmod::{ParmodState, ParmodStop, parmod};
use volar_io::run::flight::FlightReferences;
use volar_io::run::mass::MassValues;
use volar_io::run::names::RunNames;
use volar_io::run::read::{
    RunGetError, RunGetReport, RunTables, RunWarning, RunWarningKind, read_error_message,
    read_run_in, title_or_nul,
};
use volar_io::run::tables::{Constraint, UnitNames, Variable, control_constraint_key};
use volar_io::run::write::{read_otherwise, write_run};
use volar_io::text::{byte_field, typed_file_name};
use volar_io::userio::{Item, askc_split, getflt_fields, read_items};

/// The command list of OPER's menu (format 1052), with its leading blank
/// line.
pub const OPER_COMMANDS: &str = "
  C1  set level or banked  horizontal flight constraints
  C2  set steady pitch rate (looping) flight constraints
  M odify parameters                                    

 \"#\" select  run case          L ist defined run cases   
  +  add new run case          S ave run cases to file   
  -  delete  run case          F etch run cases from file
  N ame current run case       W rite forces to file     

 eX ecute run case             I nitialize variables     

  G eometry plot               T refftz Plane plot       

  ST  stability derivatives    FT  total   forces        
  SB  body-axis derivatives    FN  surface forces        
  RE  reference quantities     FS  strip   forces (FSB bodyaxes)
  DE  design changes           FE  element forces        
  O ptions                     FB  body forces           
                               HM  hinge moments         
  OB offbody flow survey       VM  strip shear,moment    
  MRF  machine-readable format CPOM OML surface pressures
";

/// OPER's menu for run case `irun` (from 1) of `tables`: the header
/// (format 1050: `CFRAC`'s `irun/nrun` and the 40-character title), the
/// variable/constraint table of that case (`CONLST`) and the command list
/// ([`OPER_COMMANDS`]), as AVL's bytes. The prompt ([`oper_prompt`])
/// follows it.
///
/// # Errors
/// [`NoConstraint`] when a variable of the case names no constraint of
/// the file.
///
/// # Panics
/// When `irun` is 0 or past the tables, or the tables were read for
/// another number of controls than the file declares.
// Ported from AVL 3.52 aoper.f: OPER (label 800: formats 1050, 1052; CFRAC; CONLST)
pub fn oper_menu(file: &AvlFile, tables: &RunTables, irun: usize) -> Result<Vec<u8>, NoConstraint> {
    let title = byte_field(title_or_nul(tables.titles[irun - 1].as_deref()), 40);
    let mut out = volar_io::text::text_bytes(&format!(
        "\n Operation of run case {irun}/{}:  {title}\n ==========================================================\n\n",
        tables.nrun
    ));
    out.extend(constraint_table(
        file,
        &tables.icon[irun - 1],
        &tables.conval[irun - 1],
    )?);
    out.extend_from_slice(OPER_COMMANDS.as_bytes());
    Ok(out)
}

/// OPER's prompt for run case `irun` of `nrun` (`ASKC` of
/// ` .OPER (case irun/nrun)^`), with the blank line before it.
// Ported from AVL 3.52 aoper.f: OPER (label 810)
#[must_use]
pub fn oper_prompt(irun: usize, nrun: usize) -> String {
    format!("\n .OPER (case {irun}/{nrun})   c>  ")
}

/// What [`oper_session`] works on.
#[derive(Debug)]
pub struct OperContext<'a> {
    /// The configuration (its controls name the table's rows).
    pub file: &'a AvlFile,
    /// The run cases.
    pub tables: &'a mut RunTables,
    /// `IRUN`: OPER's current run case (from 1).
    pub irun: &'a mut usize,
    /// `IRUNE`: MODE's run case (0 = all), which `-` keeps in range.
    pub irune: &'a mut usize,
    /// The unit names `L` prints (`PARNSET`).
    pub units: &'a UnitNames,
    /// Whether the titles stand for Latin-1 bytes (see
    /// `volar_io::run::write::write_run`).
    pub latin1: bool,
    /// Where `S` and `F` save and fetch run-case files; `None` leaves them
    /// unsupported.
    pub files: Option<&'a mut RunFiles>,
    /// The mass file's values `C1` and `C2` use (`None`: `MASINI`'s, as
    /// AVL without a mass file).
    pub mass: Option<&'a MassValues>,
    /// The `O` menu's values; `None` leaves `O` unsupported.
    pub options: Option<&'a mut OperOptions>,
    /// The `RE` menu's reference quantities; `None` leaves `RE`
    /// unsupported.
    pub references: Option<&'a mut References>,
    /// The solver `X` uses; `None` leaves `X` unsupported.
    pub solver: Option<&'a mut OperSolver>,
}

/// Where OPER's `S` and `F` commands find run-case files.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunFiles {
    /// The folder file names are taken from (AVL's working folder).
    pub dir: PathBuf,
    /// `FRNDEF`: the default run-case file name (AVL starts with the
    /// `.run` file next to the `.avl` file).
    pub default_name: String,
    /// The run files of the session that AVL takes for something else than
    /// they say, each as it was written or read last. AVL says nothing of
    /// them.
    pub misread: Vec<MisreadRunFile>,
}

/// A run file with lines that AVL takes for something else.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MisreadRunFile {
    pub path: PathBuf,
    /// Whether `S` wrote it (T3575); otherwise the session read it (T3580).
    pub saved: bool,
    /// Those lines, from 1, and what AVL does with each:
    /// [`read_otherwise`]'s of a saved file, the [`RunWarningKind::ReadAs`]
    /// ones of a file that was read.
    pub lines: Vec<(usize, String)>,
}

impl RunFiles {
    /// Keeps the lines of `path` that AVL takes for something else (none:
    /// forgets the file), instead of those told of it before.
    pub fn keep_misread(&mut self, path: PathBuf, saved: bool, lines: Vec<(usize, String)>) {
        let plain = |p: &std::path::Path| p.strip_prefix(".").unwrap_or(p).to_path_buf();
        let path = plain(&path);
        self.misread.retain(|m| m.path != path);
        if !lines.is_empty() {
            self.misread.push(MisreadRunFile { path, saved, lines });
        }
    }
}

/// The lines of a run file that `RUNGET` read as something else than they
/// say, without a word (T3573).
#[must_use]
pub fn misread_lines(report: &RunGetReport) -> Vec<(usize, String)> {
    let read_as = |w: &&RunWarning| matches!(w.kind, RunWarningKind::ReadAs(_));
    let misread = report.warnings.iter().filter(read_as);
    misread.map(|w| (w.line, w.message())).collect()
}

/// Why [`oper_session`] stopped before the blank line that leaves OPER.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OperStop {
    /// The input ended while OPER waited for a line.
    InputEnded,
    /// A command this replay does not handle (as `askc_split` gave it,
    /// one of [`NOT_PORTED`], or of [`NEEDS_CONTEXT`] and [`LISTINGS`]
    /// without their context):
    /// everything but `?`, a run-case number, `+`, `-`, `N`, `L`, `M`,
    /// `C1`, `C2`, the variable keys, `S` and `F` when the context has
    /// [`RunFiles`], `O` when it has [`OperOptions`], `RE` when it has
    /// [`References`] and `X` when it has an [`OperSolver`].
    Unsupported(String),
    /// A variable of the current case names no constraint.
    NoConstraint(NoConstraint),
    /// `F` read a file with a blank value or run-case index, where AVL
    /// stops with "Fortran runtime error: End of file" (1-based line).
    RunCrash { line: usize },
    /// `S` could not open its file, or an opened file could not be written
    /// whole (AVL ends in both cases): the file and why.
    WriteFailed(String),
    /// `M`'s `MN` with an out-of-range Mach number on its own line, which
    /// AVL refuses forever ([`volar_dyn::parmod::ParmodStop::MachLoop`]).
    MachLoop,
    /// `X` or `XX` met a trim error other than "Cannot trim" or "Trim
    /// convergence failed" (a missing constraint, a solver error or a
    /// singular Newton system, where AVL goes on with NaN; VOLAR stops the
    /// replay): the error's text. Those two print their steps and message
    /// and the menu goes on, as in AVL.
    Trim(String),
}

/// The stop in a sentence, after "OPER stopped: " (T3908).
impl std::fmt::Display for OperStop {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::InputEnded => ParmodStop::InputEnded.fmt(f),
            Self::MachLoop => ParmodStop::MachLoop.fmt(f),
            Self::Unsupported(command) => {
                write!(
                    f,
                    "VOLAR does not replay the command {:?}",
                    command.trim_end()
                )
            }
            Self::NoConstraint(e) => e.fmt(f),
            Self::RunCrash { line } => write!(
                f,
                "line {line} of the run case file ends before its number, where AVL ends with \
                 \"Fortran runtime error: End of file\""
            ),
            Self::WriteFailed(why) => {
                write!(f, "can't write {why} (AVL ends there with an error too)")
            }
            Self::Trim(why) => f.write_str(why),
        }
    }
}

impl std::error::Error for OperStop {}

/// What a trim error that ends the replay says: of a singular system also what
/// AVL does.
fn trim_stop(e: &TrimError) -> OperStop {
    OperStop::Trim(match e {
        TrimError::Singular { .. } => {
            format!("the trim can't be solved ({e}), where AVL goes on with NaN")
        }
        e => e.to_string(),
    })
}

/// OPER's commands this replay does not port (it stops with
/// [`OperStop::Unsupported`] there), and those it handles only with their
/// context ([`RunFiles`], [`OperOptions`], [`References`],
/// [`OperSolver`]). Any other unknown command prints "* Option not
/// recognized" as AVL does.
pub const NOT_PORTED: [&str; 2] = ["G   ", "T   "];

/// OPER's commands this replay handles only with their context:
/// [`RunFiles`] (`S`, `F`), [`OperOptions`] (`O`), [`References`] (`RE`)
/// and an [`OperSolver`] (`X`, `XX` and the listings of [`LISTINGS`]);
/// `W` needs both [`RunFiles`] and an [`OperSolver`]; `DE` an
/// [`OperSolver`] (which keeps `DELDES`), and `OB` too (its files need
/// [`RunFiles`]); `CPOM` needs both.
pub const NEEDS_CONTEXT: [&str; 10] = [
    "S   ", "F   ", "O   ", "RE  ", "X   ", "XX  ", "W   ", "DE  ", "OB  ", "CPOM",
];

/// OPER's listing commands of the last solution and what they print.
pub const LISTINGS: [(&str, Listing); 12] = [
    ("FT  ", Listing::Ft),
    ("FN  ", Listing::Fn),
    ("FS  ", Listing::Fs),
    ("FSB ", Listing::Fsb),
    ("FE  ", Listing::Fe),
    ("FB  ", Listing::Fb),
    ("HM  ", Listing::Hm),
    ("VM  ", Listing::Vm),
    ("CN  ", Listing::Cn),
    ("ST  ", Listing::St),
    ("SM  ", Listing::Sm),
    ("SB  ", Listing::Sb),
];

/// AVL's run-case limit `NRMAX`.
const NRMAX: usize = volar_io::run::lines::NRMAX as usize;

/// OPER's menu loop for its run-case commands, replayed line by line: the
/// menu before each command and the prompt, `?`, a number (`READ` of the
/// command: out of range is limited, "* Run case index was limited to
/// available range"; not a whole number, "* Invalid command: "), `+`
/// (copies the current case after it and moves to it), `-` (deletes it;
/// "* Cannot delete one remaining run case"), `N` (names the case from
/// the argument, or asks: a blank answer keeps the name), `L` (`RUNSAV`
/// to the terminal), the variable commands (`CONSET`), `C1` and `C2`
/// ([`crate::trimmenu::trim_menu`]), `M` (`PARMOD` on `IRUN`), `S` and
/// `F` (with [`RunFiles`]), `O` (with [`OperOptions`]:
/// [`crate::options::options_menu`]), `RE` (with [`References`]:
/// [`crate::refmenu::reference_menu`]), `X` (with an [`OperSolver`]:
/// [`crate::operx::execute`]) and the blank line that leaves. Returns the
/// terminal text as AVL's bytes.
///
/// # Errors
/// [`OperStop`] when the input ends, a command is not one of these, or a
/// case's table cannot be printed.
// Ported from AVL 3.52 aoper.f: OPER (run-case commands)
pub fn oper_session<'i>(
    cx: &mut OperContext<'_>,
    input: impl IntoIterator<Item = &'i str>,
) -> (Vec<u8>, Result<(), OperStop>) {
    let mut lines = input.into_iter();
    let mut out = Vec::new();
    let r = volar_io::text::with_latin1_widths(cx.latin1, || run(cx, &mut lines, &mut out));
    (out, r)
}

fn run<'i>(
    cx: &mut OperContext<'_>,
    lines: &mut impl Iterator<Item = &'i str>,
    out: &mut Vec<u8>,
) -> Result<(), OperStop> {
    let say = |out: &mut Vec<u8>, text: &str| {
        out.push(b' ');
        out.extend_from_slice(text.as_bytes());
        out.push(b'\n');
    };
    if let Some(s) = cx.solver.as_deref_mut() {
        s.latin1 = cx.latin1;
    }
    // Label 800 prints the menu; label 810 (after a failed X, a refused save or a
    // failed fetch) only the prompt.
    // The prompt shows CRUN, which label 800 sets (CFRAC): after a failed
    // fetch it keeps the old NRUN.
    let mut menu = true;
    // W's forces file (`FNOUT`, `LUOUT` open when `LWRIT`), reset at
    // each entry to OPER as AVL does.
    let mut forces: Option<(String, std::fs::File)> = None;
    // `USEMRF`: listings in machine-readable format after `MRF`.
    let mut use_mrf = false;
    // LSOL is false at each entry to OPER: the listings need a new `X`.
    if let Some(s) = cx.solver.as_deref_mut() {
        s.last = None;
    }
    // `RINP`: DE's numbers, kept from line to line (a lone `k` takes the
    // change the last pair left).
    let mut rinp = [0.0; 20];
    let mut crun = (*cx.irun, cx.tables.nrun);
    loop {
        if menu {
            out.extend(oper_menu(cx.file, cx.tables, *cx.irun).map_err(OperStop::NoConstraint)?);
            crun = (*cx.irun, cx.tables.nrun);
        }
        menu = true;
        out.extend_from_slice(oper_prompt(crun.0, crun.1).as_bytes());
        let line = lines.next().ok_or(OperStop::InputEnded)?;
        let (com, arg) = askc_split(line);
        let t = &mut *cx.tables;
        match com.as_str() {
            "    " => return Ok(()),
            "?   " => {}
            "+   " => {
                if t.nrun == NRMAX {
                    out.push(b'\n');
                    say(out, "* Run case array limit NRMAX reached");
                } else {
                    t.nrun += 1;
                    for jr in (*cx.irun + 1..=t.nrun).rev() {
                        t.copy_case(jr, jr - 1);
                    }
                    say(out, "Initializing new run case from current one");
                    *cx.irun += 1;
                }
            }
            "-   " => {
                if t.nrun <= 1 {
                    out.push(b'\n');
                    say(out, "* Cannot delete one remaining run case");
                } else {
                    for jr in *cx.irun..t.nrun {
                        t.copy_case(jr, jr + 1);
                    }
                    t.nrun -= 1;
                    *cx.irun = (*cx.irun).min(t.nrun).max(1);
                    *cx.irune = (*cx.irune).min(t.nrun).max(1);
                }
            }
            c if c.as_bytes()[0].is_ascii_digit() => {
                match read_items(c, &[Item::Integer]) {
                    Ok(f) => {
                        // An integer item reads as an exact i32 value; a
                        // null one keeps IRUN.
                        #[allow(clippy::cast_possible_truncation)]
                        let v = f[0].value.map_or(*cx.irun as i64, |v| v as i64);
                        #[allow(clippy::cast_possible_wrap)]
                        let n = t.nrun as i64;
                        if v < 1 || v > n {
                            say(out, "* Run case index was limited to available range");
                        }
                        #[allow(clippy::cast_sign_loss, clippy::cast_possible_truncation)]
                        let ir = v.clamp(1, n) as usize;
                        *cx.irun = ir;
                    }
                    Err(_) => say(out, &format!("* Invalid command: {c}")),
                }
            }
            "N   " => {
                let ir = *cx.irun;
                let new = if arg.is_empty() {
                    let old = byte_field(title_or_nul(t.titles[ir - 1].as_deref()), 40);
                    out.extend(volar_io::text::text_bytes(&format!(
                        "\n Enter run case name:  {old}\n"
                    )));
                    let answer: String = lines
                        .next()
                        .ok_or(OperStop::InputEnded)?
                        .chars()
                        .take(80)
                        .collect();
                    (!answer.trim_matches(' ').is_empty()).then_some(answer)
                } else {
                    Some(arg)
                };
                if let Some(title) = new {
                    // RTITLE is CHARACTER*40.
                    let title: String = title.chars().take(40).collect();
                    t.titles[ir - 1] = Some(title.trim_end_matches(' ').to_string());
                }
            }
            "L   " => {
                let controls = cx.file.control_name_bytes();
                out.extend(write_run(t, &controls, cx.units, cx.latin1));
            }
            "C   " if matches!(trim_number(&arg), Some(1 | 2)) => {
                let kind = if trim_number(&arg) == Some(1) {
                    TrimKind::Level
                } else {
                    TrimKind::Looping
                };
                let h = &cx.file.header;
                let default = MassValues::default();
                let mut tx = TrimContext {
                    tables: cx.tables,
                    irun: cx.irun,
                    refs: FlightReferences {
                        sref: h.sref_used(),
                        cref: h.cref_used(),
                        bref: h.bref_used(),
                    },
                    mass: cx.mass.unwrap_or(&default),
                    units: cx.units,
                };
                let mut text = String::new();
                let r = trim_menu(kind, &mut tx, lines, &mut text);
                out.extend(text_bytes(&text, cx.latin1));
                r.map_err(|_| OperStop::InputEnded)?;
            }
            "X   " if cx.solver.is_some() => {
                let s = cx.solver.as_deref_mut().expect("checked");
                match execute(
                    s,
                    cx.tables,
                    *cx.irun,
                    cx.options.as_deref(),
                    cx.references.as_deref(),
                    out,
                ) {
                    // AVL printed the steps and the message; LSOL stays
                    // false and the session keeps the state the trim left.
                    Ok(_) => {}
                    // AVL's `IF(.NOT.LSOL) GO TO 810`: the prompt only.
                    Err(TrimError::TooLarge { .. } | TrimError::NotConverged { .. }) => {
                        menu = false;
                    }
                    Err(e) => return Err(trim_stop(&e)),
                }
            }
            "XX  " if cx.solver.is_some() => {
                let s = cx.solver.as_deref_mut().expect("checked");
                execute_all(
                    s,
                    cx.tables,
                    *cx.irun,
                    cx.options.as_deref(),
                    cx.references.as_deref(),
                    out,
                )
                .map_err(|e: TrimError| trim_stop(&e))?;
            }
            "RE  " if cx.references.is_some() => {
                let r = cx.references.as_deref_mut().expect("checked");
                r.solution_stale = false;
                let mut text = String::new();
                let res = reference_menu(r, cx.tables, *cx.irun, lines, &mut text);
                if let Some(s) = cx.solver.as_deref_mut() {
                    set_references(s, r);
                    let parval = &cx.tables.parval[*cx.irun - 1];
                    s.survey.xyz_ref = case_reference(parval);
                    s.cdref = parval[volar_io::run::tables::Parameter::Cd0 as usize];
                }
                // X, Y, Z set LSRD false: the solver's bodies' setup is
                // built again about the new point at the next X (without a
                // solver the flag stays for the caller).
                if r.body_setup_stale
                    && let Some(s) = cx.solver.as_deref_mut()
                {
                    r.body_setup_stale = false;
                    s.session.reset_body_setup();
                }
                out.extend(text_bytes(&text, cx.latin1));
                // An item that changes the solution sets LSOL false.
                if r.solution_stale
                    && let Some(s) = cx.solver.as_deref_mut()
                {
                    s.last = None;
                }
                res.map_err(|_| OperStop::InputEnded)?;
            }
            "O   " if cx.options.is_some() => {
                let o = cx.options.as_deref_mut().expect("checked");
                let mut text = String::new();
                let r = options_menu(o, lines, &mut text);
                out.extend(text_bytes(&text, cx.latin1));
                // MODE reads the menu from the solver (T2783), with VOLAR's
                // own rate-terms switch (T1065).
                if let Some(s) = cx.solver.as_deref_mut() {
                    leave_options(s, o);
                    s.rate_terms = o.rate_terms;
                    s.lag_along = o.lag_along;
                    s.lag_pairs.clone_from(&o.lag_pairs);
                    s.polars = o.polars;
                }
                r.map_err(|_| OperStop::InputEnded)?;
            }
            c if cx.solver.is_some() && LISTINGS.iter().any(|(k, _)| *k == c) => {
                let which = LISTINGS.iter().find(|(k, _)| *k == c).expect("matched").1;
                let s = cx.solver.as_deref_mut().expect("checked");
                let Some(mut text) = last_listing_as(
                    s,
                    cx.tables,
                    *cx.irun,
                    cx.references.as_deref(),
                    which,
                    use_mrf,
                ) else {
                    say(out, "* Execute flow calculation first!");
                    continue;
                };
                // VOLAR's own (T1063): the alpha-dot block after ST's text
                // when the options' AD switch is on.
                if which == Listing::St
                    && !use_mrf
                    && cx.options.as_deref().is_some_and(|o| o.alpha_dot)
                {
                    text += &alpha_dot_listing(s).unwrap_or_default();
                }
                // GETFILE: the file name from the line, or asked (ASKS).
                let name = if arg.is_empty() {
                    out.extend_from_slice(
                        b"\nEnter filename, or <return> for screen output   s>  ",
                    );
                    lines.next().ok_or(OperStop::InputEnded)?.to_string()
                } else {
                    arg.clone()
                };
                let sym = symmetry_lines(cx.file, cx.options.as_deref());
                // OUTTOT's symmetry lines always go to the screen: inside
                // the listing when it is shown there, alone for a file.
                // FT's text calls OUTTOT, and so do the text derivative
                // listings ST, SB and SM (DERMATS, DERMATB, DERMATM).
                let ft_text =
                    matches!(which, Listing::Ft | Listing::St | Listing::Sb | Listing::Sm)
                        && !use_mrf;
                if name.trim_matches(' ').is_empty() {
                    let text = if ft_text {
                        with_symmetry(&text, &sym)
                    } else {
                        text
                    };
                    out.extend_from_slice(mrftot_note(which, use_mrf).as_bytes());
                    out.extend(text_bytes(&text, cx.latin1));
                } else {
                    let bytes = text_bytes(&text, cx.latin1);
                    let note = if ft_text {
                        sym
                    } else {
                        mrftot_note(which, use_mrf)
                    };
                    let Some(files) = cx.files.as_deref() else {
                        return Err(OperStop::Unsupported(com));
                    };
                    let path = files
                        .dir
                        .join(&*typed_file_name(name.trim_end_matches(' '), cx.latin1));
                    write_listing(&path, &bytes, &note, out, lines)?;
                }
            }
            "W   " if cx.solver.is_some() && cx.files.is_some() => {
                let shown = forces.as_ref().map_or("", |(n, _)| n.trim_matches(' '));
                out.extend_from_slice(format!("Enter forces output file: {shown}\n").as_bytes());
                let name = lines.next().ok_or(OperStop::InputEnded)?;
                if !name.trim_matches(' ').is_empty() {
                    // OPEN with STATUS='UNKNOWN': an old file is rewritten.
                    let dir = &cx.files.as_deref().expect("checked").dir;
                    let path = dir.join(&*typed_file_name(name.trim_end_matches(' '), cx.latin1));
                    let file = std::fs::File::create(&path)
                        .map_err(|e| OperStop::WriteFailed(format!("{}: {e}", path.display())))?;
                    forces = Some((name.to_string(), file));
                }
                let Some((name, file)) = forces.as_mut() else {
                    say(out, "No action taken.");
                    continue;
                };
                let print = cx
                    .options
                    .as_deref()
                    .map_or([true, false, false, false], |o| o.print);
                let s = cx.solver.as_deref_mut().expect("checked");
                for (on, l) in
                    print
                        .iter()
                        .zip([Listing::Ft, Listing::Fn, Listing::Fs, Listing::Fe])
                {
                    if !on {
                        continue;
                    }
                    // Without a solution AVL writes whatever its arrays
                    // hold; VOLAR stops.
                    let text = last_listing_as(
                        s,
                        cx.tables,
                        *cx.irun,
                        cx.references.as_deref(),
                        l,
                        use_mrf,
                    )
                    .ok_or_else(|| OperStop::Unsupported(com.clone()))?;
                    let note = if l == Listing::Ft && !use_mrf {
                        symmetry_lines(cx.file, cx.options.as_deref())
                    } else {
                        mrftot_note(l, use_mrf)
                    };
                    out.extend_from_slice(note.as_bytes());
                    std::io::Write::write_all(file, &text_bytes(&text, cx.latin1)).map_err(
                        |e| OperStop::WriteFailed(format!("{}: {e}", name.trim_matches(' '))),
                    )?;
                }
            }
            "MRF " => {
                use_mrf = true;
                out.extend_from_slice(
                    b"MRF: all subsequent output in full-precision machine readable format\n",
                );
            }
            "DE  " if cx.solver.is_some() => {
                let names = cx.file.design_names();
                if names.is_empty() {
                    say(out, "* No design parameters are declared");
                    menu = false;
                    continue;
                }
                let s = cx.solver.as_deref_mut().expect("checked");
                design_menu(s, &names, &mut rinp, lines, out)?;
            }
            "OB  " if cx.solver.is_some() => {
                let s = cx.solver.as_deref_mut().expect("checked");
                follow(s, cx.tables, cx.references.as_deref());
                let dir = cx.files.as_deref().map(|f| f.dir.as_path());
                survey_menu(s, dir, lines, out)?;
            }
            "CPOM" if cx.solver.is_some() && cx.files.is_some() => {
                let s = cx.solver.as_deref().expect("checked");
                let dir = &cx.files.as_deref().expect("checked").dir;
                surface_pressures(s, dir, cx.latin1, out)?;
            }
            "M   " => {
                let mut st = ParmodState {
                    tables: cx.tables,
                    irun: cx.irun,
                    irune: cx.irune,
                };
                let ire = *st.irun;
                let (text, r) = parmod(&mut st, cx.units, ire, &mut *lines);
                out.extend(text_bytes(&text, cx.latin1));
                r.map_err(|e| match e {
                    ParmodStop::InputEnded => OperStop::InputEnded,
                    ParmodStop::MachLoop => OperStop::MachLoop,
                })?;
            }
            "S   " | "F   " if cx.files.is_some() => {
                menu = save_or_fetch(cx, com.starts_with('S'), lines, out)?;
            }
            "I   " => {
                // ALFA, BETA, WROT, DELCON, DELDES zeroed; LSOL false.
                if let Some(s) = cx.solver.as_deref_mut() {
                    s.session.clear_state();
                    s.last = None;
                    s.deldes.fill(0.0);
                }
            }
            _ => {
                if !conset(cx, &com, &arg, lines, out)? {
                    if NOT_PORTED.contains(&com.as_str())
                        || NEEDS_CONTEXT.contains(&com.as_str())
                        || LISTINGS.iter().any(|(c, _)| *c == com)
                    {
                        return Err(OperStop::Unsupported(com));
                    }
                    out.extend_from_slice(b"\n * Option not recognized\n");
                }
            }
        }
    }
}

/// `CPOM`: the pressures on the outer surface with the last loads, written
/// to `cpoml.dat` in `dir` (over an older one); or AVL's refusal.
// Ported from AVL 3.52 aoml.f: CPOML
fn surface_pressures(
    s: &OperSolver,
    dir: &Path,
    latin1: bool,
    out: &mut Vec<u8>,
) -> Result<(), OperStop> {
    let surfaces = match oml_surfaces(&s.mesh, &s.dcp) {
        Ok(v) => v,
        Err(e) => {
            out.extend_from_slice(e.to_string().as_bytes());
            return Ok(());
        }
    };
    let path = dir.join(OML_FILE);
    std::fs::write(&path, text_bytes(&oml_text(&surfaces), latin1))
        .map_err(|e| OperStop::WriteFailed(format!("{}: {e}", path.display())))
}

/// `TRMSET`'s `CNUM = COMARG(1:2)`: 1 for `C1`, 2 for `C2` (the
/// argument `1` or `2` followed by a blank or nothing).
fn trim_number(arg: &str) -> Option<u8> {
    let mut c = arg.chars();
    let n = match c.next()? {
        '1' => 1,
        '2' => 2,
        _ => return None,
    };
    matches!(c.next(), None | Some(' ')).then_some(n)
}

/// `STRIP`ped text of a `CHARACTER` variable.
/// AVL's top-level `CASE f` (avl.f) on OPER's run cases: the file from
/// `arg`, or asked (" Enter run case filename: " and the last name; a
/// blank answer keeps it, or does nothing when there is none), then
/// RUNGET with its messages and the titles (format 1025). The caller does
/// `VARINI` (the solver's state cleared, `LSOL` false). Returns the
/// terminal text as AVL's bytes.
///
/// # Errors
/// [`OperStop::InputEnded`] when the input ends at the question,
/// [`OperStop::RunCrash`] where AVL's RUNGET crashes.
///
/// # Panics
/// Without [`RunFiles`] in `cx`.
// Ported from AVL 3.52 avl.f: AVL (CASE)
pub fn case_command<'i>(
    cx: &mut OperContext<'_>,
    arg: &str,
    lines: &mut impl Iterator<Item = &'i str>,
) -> (Vec<u8>, Result<(), OperStop>) {
    let mut out = Vec::new();
    let files = cx.files.as_deref_mut().expect("RunFiles");
    if stripped(arg).is_empty() {
        let shown = stripped(&files.default_name).to_string();
        // FRNDEF(1:MAX(LENF,1)): one blank for an empty name.
        out.extend_from_slice(b" Enter run case filename: ");
        out.extend(text_bytes(
            if shown.is_empty() { " " } else { &shown },
            cx.latin1,
        ));
        out.push(b'\n');
        let Some(answer) = lines.next() else {
            return (out, Err(OperStop::InputEnded));
        };
        let answer: String = answer.chars().take(256).collect();
        if stripped(&answer).is_empty() {
            if shown.is_empty() {
                return (out, Ok(()));
            }
        } else {
            files.default_name = answer;
        }
    } else {
        files.default_name = arg.to_string();
    }
    files.default_name = stripped(&files.default_name).to_string();
    let name = files.default_name.trim_end_matches(' ').to_string();
    let path = files.dir.join(&*typed_file_name(&name, cx.latin1));
    let r = fetch(cx, &name, &path, &mut out, true).map(|_| ());
    (out, r)
}

/// A run case's reference point, `PARVAL(IPXCG..IPZCG)`.
fn case_reference(parval: &[f64]) -> [f64; 3] {
    use volar_io::run::tables::Parameter::{XCg, YCg, ZCg};
    [XCg, YCg, ZCg].map(|p| parval[p as usize])
}

pub(crate) fn stripped(s: &str) -> &str {
    s.trim_matches(' ')
}

/// `GNAME` is `CHARACTER*16`.
const GNAME_LENGTH: usize = 16;

/// OPER's `DE`: the table of design changes (format 1036/1037), then
/// `k, change` lines until a blank one (`?` shows the table again). AVL
/// quirks kept: only a line's first pair counts; a lone `k` takes the
/// change left in `RINP` by the last line; "* Bad input" asks again. An
/// index out of range prints "Index k out of bounds. Input ignored." (AVL
/// then writes `DELDES(N)` out of bounds anyway; VOLAR ignores it).
fn design_menu<'l>(
    s: &mut OperSolver,
    names: &[&str],
    rinp: &mut [f64; 20],
    lines: &mut impl Iterator<Item = &'l str>,
    out: &mut Vec<u8>,
) -> Result<(), OperStop> {
    'table: loop {
        out.extend_from_slice(
            b"\n ================================================\n Current design parameter changes:\n\n    k   Parameter      change\n",
        );
        for (k, name) in names.iter().enumerate() {
            out.extend_from_slice(format!(" {:4}   ", k + 1).as_bytes());
            out.extend(volar_io::text::text_bytes(&byte_field(name, GNAME_LENGTH)));
            out.extend_from_slice(fortran_g(s.deldes[k], 14, 5).as_bytes());
            out.push(b'\n');
        }
        out.extend_from_slice(b"\n");
        let mut prompt = true;
        loop {
            if prompt {
                out.extend_from_slice(b" Enter  k, design changes (<return> if done) ...\n");
            }
            prompt = false;
            let line = lines.next().ok_or(OperStop::InputEnded)?.trim_matches(' ');
            if line.starts_with('?') {
                continue 'table;
            }
            if line.is_empty() {
                return Ok(());
            }
            let mut a = [0.0; 40];
            a[..20].copy_from_slice(rinp);
            let Ok(n) = volar_io::userio::getflt(line, &mut a, 40) else {
                out.extend_from_slice(b" * Bad input\n");
                prompt = true;
                continue;
            };
            rinp.copy_from_slice(&a[..20]);
            if n == 0 {
                continue 'table;
            }
            let k = a[0].trunc();
            if k >= 1.0 && k <= names.len() as f64 {
                #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
                let k = k as usize;
                s.deldes[k - 1] = a[1];
            } else {
                out.extend_from_slice(b" Index k out of bounds. Input ignored.\n");
            }
            s.last = None;
        }
    }
}

/// The line `MRFTOT` prints on the screen whenever it writes (its debug
/// `write(*,...)`): after `MRF`, for `FT` (`TOT`) and the derivative
/// listings (`DERMATS`, `DERMATM`, `DERMATB`); empty otherwise.
fn mrftot_note(which: Listing, use_mrf: bool) -> String {
    let id = match which {
        Listing::Ft => "TOT",
        Listing::St => "DERMATS",
        Listing::Sm => "DERMATM",
        Listing::Sb => "DERMATB",
        _ => return String::new(),
    };
    if use_mrf {
        format!("mrftot: fileid = {id}\n")
    } else {
        String::new()
    }
}

/// `GETFILE` with a file name and the listing's write: an existing file
/// asks "Append/Overwrite/Cancel" (`A` or `a` appends, `O` or `o`
/// overwrites, any other answer prints "* Data not written"); a new file
/// is created; a name that cannot be opened prints "* Filename error *".
// Ported from AVL 3.52 aoper.f: GETFILE
pub(crate) fn write_listing<'l>(
    path: &std::path::Path,
    bytes: &[u8],
    note: &str,
    out: &mut Vec<u8>,
    lines: &mut impl Iterator<Item = &'l str>,
) -> Result<(), OperStop> {
    use std::io::Write;
    let failed = |e: std::io::Error| OperStop::WriteFailed(format!("{}: {e}", path.display()));
    if path.is_file() {
        out.extend_from_slice(b"\n File exists.  Append/Overwrite/Cancel  (A/O/C)?  C\n");
        let ans = lines.next().ok_or(OperStop::InputEnded)?;
        match ans.bytes().next().unwrap_or(b' ') {
            b'A' | b'a' => {
                out.extend_from_slice(note.as_bytes());
                let mut f = std::fs::OpenOptions::new()
                    .append(true)
                    .open(path)
                    .map_err(failed)?;
                f.write_all(bytes).map_err(failed)?;
            }
            b'O' | b'o' => {
                out.extend_from_slice(note.as_bytes());
                std::fs::write(path, bytes).map_err(failed)?;
            }
            _ => out.extend_from_slice(b" * Data not written\n"),
        }
    } else if let Ok(mut f) = std::fs::File::create(path) {
        out.extend_from_slice(note.as_bytes());
        // A full disk ends AVL here.
        f.write_all(bytes).map_err(failed)?;
    } else {
        out.extend_from_slice(b" * Filename error *\n");
    }
    Ok(())
}

/// A title or message as AVL's bytes (Latin-1 when the session reads its
/// files as Latin-1).
pub(crate) fn text_bytes(s: &str, latin1: bool) -> Vec<u8> {
    latin1
        .then(|| volar_io::text::latin1_bytes(s))
        .flatten()
        .unwrap_or_else(|| s.as_bytes().to_vec())
}

/// OPER's `S` (save the run cases, asking before overwriting: `LOWRIT`)
/// and `F` (fetch them: `RUNGET`, then the list of titles). The file name
/// is asked with `FRNDEF` as the default; a blank answer keeps it, any
/// other answer becomes the new default. Returns whether the menu follows
/// (`false`: label 810, the prompt only, after "Run cases not saved" or a
/// failed fetch).
// Ported from AVL 3.52 aoper.f: OPER (commands S and F)
// Ported from AVL 3.52 avl.f: LOWRIT
fn save_or_fetch<'i>(
    cx: &mut OperContext<'_>,
    save: bool,
    lines: &mut impl Iterator<Item = &'i str>,
    out: &mut Vec<u8>,
) -> Result<bool, OperStop> {
    let files = cx.files.as_deref_mut().expect("checked by the caller");
    // FRNDEF is STRIPped, then printed (formats 2040 and 2050).
    files.default_name = stripped(&files.default_name).to_string();
    out.extend_from_slice(b" Enter run case filename: ");
    out.extend(text_bytes(&files.default_name, cx.latin1));
    out.push(b'\n');
    // FNNEW is CHARACTER*256.
    let answer: String = lines
        .next()
        .ok_or(OperStop::InputEnded)?
        .chars()
        .take(256)
        .collect();
    if !stripped(&answer).is_empty() {
        files.default_name = answer;
    }
    // OPEN takes the name without its trailing blanks.
    let name = files.default_name.trim_end_matches(' ').to_string();
    let path = files.dir.join(&*typed_file_name(&name, cx.latin1));
    let controls = cx.file.control_name_bytes();
    if save {
        if path.exists() {
            // LOWRIT: FNAME(1:K) with K = INDEX(FNAME,' '), the first blank
            // of the 256-character name (none: K = 0).
            let padded = format!("{:<256}", files.default_name);
            let k = padded.find(' ').map_or(0, |k| k + 1);
            out.extend_from_slice(b" File  ");
            out.extend(text_bytes(&padded[..k], cx.latin1));
            out.extend_from_slice(b" exists.  Overwrite?  Y\n");
            // ANS is CHARACTER*1: INDEX('Nn',ANS) = 0 overwrites.
            let ans = lines.next().ok_or(OperStop::InputEnded)?;
            if matches!(ans.chars().next(), Some('N' | 'n')) {
                out.extend_from_slice(b" Run cases not saved\n");
                return Ok(false);
            }
        }
        let bytes = write_run(cx.tables, &controls, cx.units, cx.latin1);
        let lines = read_otherwise(&bytes, cx.tables, &controls);
        std::fs::write(&path, bytes)
            .map_err(|e| OperStop::WriteFailed(format!("{}: {e}", path.display())))?;
        files.keep_misread(path, true, lines);
        return Ok(true);
    }
    fetch(cx, &name, &path, out, false)
}

/// RUNGET of `path` into OPER's run cases with its messages, for OPER's
/// `F` (`top` false: format 2055, IRUN limited to the new count) and the
/// top-level `CASE` (`top` true: format 1025, IRUN kept).
fn fetch(
    cx: &mut OperContext<'_>,
    name: &str,
    path: &std::path::Path,
    out: &mut Vec<u8>,
    top: bool,
) -> Result<bool, OperStop> {
    let (read, misread) = run_file(cx.file, cx.tables, cx.latin1, (name, path), out, top)?;
    if let Some(files) = cx.files.as_deref_mut() {
        files.keep_misread(path.to_path_buf(), false, misread);
    }
    if read && !top {
        *cx.irun = (*cx.irun).min(cx.tables.nrun);
    }
    Ok(read)
}

/// The text AVL's start-up prints as it reads the run case file `path`,
/// shown as `name` (T1056): RUNGET's messages, then the titles, and
/// whether the file was read (otherwise AVL goes on with its default case).
///
/// # Errors
/// [`OperStop::RunCrash`] where AVL's RUNGET crashes.
pub fn start_up_run_file(
    file: &AvlFile,
    latin1: bool,
    name: &str,
    path: &std::path::Path,
) -> Result<(Vec<u8>, bool), OperStop> {
    let mut tables = RunTables::zeroed(file.control_name_bytes().len());
    let mut out = Vec::new();
    // T3209: as AVL's bytes in any encoding, so that a title cut inside a
    // character shows its first bytes.
    let name = if latin1 {
        name.to_string()
    } else {
        name.bytes().map(char::from).collect()
    };
    let (read, _) = run_file(file, &mut tables, true, (&name, path), &mut out, true)?;
    Ok((out, read))
}

/// RUNGET and the list of titles, for [`fetch`] and [`start_up_run_file`]:
/// whether the file was read, and its [`misread_lines`].
fn run_file(
    file: &AvlFile,
    tables: &mut RunTables,
    latin1: bool,
    (name, path): (&str, &std::path::Path),
    out: &mut Vec<u8>,
    top: bool,
) -> Result<(bool, Vec<(usize, String)>), OperStop> {
    let controls = file.control_name_bytes();
    let shown = stripped(name).to_string();
    let Ok(bytes) = std::fs::read(path) else {
        out.extend_from_slice(b"\n Run case file  ");
        out.extend(text_bytes(&shown, latin1));
        out.extend_from_slice(b"  open error\n");
        return Ok((false, Vec::new()));
    };
    // T3209: in a session of bytes the file's texts are bytes too.
    let report = read_run_in(&bytes, latin1, &RunNames::new(&controls), tables);
    let misread = misread_lines(&report);
    for m in &report.messages {
        out.extend(text_bytes(m, report.latin1));
        out.push(b'\n');
    }
    match report.error {
        Some(RunGetError::AvlCrash { line }) => Err(OperStop::RunCrash { line }),
        Some(RunGetError::ReadError { line, text }) => {
            out.extend(text_bytes(
                &read_error_message(&shown, line, &text),
                report.latin1,
            ));
            out.push(b'\n');
            Ok((false, misread))
        }
        None => {
            // Format 2055: the list of titles (CHARACTER*40), and the
            // record end of the next repeat of its group.
            out.extend_from_slice(if top {
                b"\n\n Run cases read  ...\n".as_slice()
            } else {
                b" Run cases read in ...\n".as_slice()
            });
            for ir in 1..=tables.nrun {
                let title = title_or_nul(tables.titles[ir - 1].as_deref());
                let title =
                    volar_io::text::with_latin1_widths(report.latin1, || byte_field(title, 40));
                out.extend_from_slice(format!(" {ir:>4}: ").as_bytes());
                out.extend(text_bytes(&title, report.latin1));
                out.push(b'\n');
            }
            out.push(b'\n');
            Ok((true, misread))
        }
    }
}

/// The names `CONSET` works with: `VARKEY`, `VARNAM`, `CONKEY` and
/// `CONNAM` of the fixed variables and constraints, then the controls.
struct Names {
    varkey: Vec<Vec<u8>>,
    varnam: Vec<Vec<u8>>,
    conkey: Vec<Vec<u8>>,
    connam: Vec<Vec<u8>>,
}

fn names(file: &AvlFile) -> Names {
    let rows = control_rows(file);
    let pad = |b: &[u8], n: usize| {
        let mut v = b[..b.len().min(n)].to_vec();
        v.resize(n, b' ');
        v
    };
    let fixed_keys = [
        "A lpha",
        "B eta",
        "R oll  rate",
        "P itch rate",
        "Y aw   rate",
    ];
    Names {
        varkey: fixed_keys
            .iter()
            .map(|k| pad(k.as_bytes(), 12))
            .chain(rows.iter().map(|r| r.key.to_vec()))
            .collect(),
        varnam: Variable::ALL
            .iter()
            .map(|v| v.name().to_vec())
            .chain(rows.iter().map(|r| r.constraint.to_vec()))
            .collect(),
        conkey: Constraint::ALL
            .iter()
            .map(|c| pad(&c.key(), 3))
            .chain(
                rows.iter()
                    .map(|r| control_constraint_key(r.number).to_vec()),
            )
            .collect(),
        connam: Constraint::ALL
            .iter()
            .map(|c| c.name().to_vec())
            .chain(rows.iter().map(|r| r.constraint.to_vec()))
            .collect(),
    }
}

/// `D<n>` typed with a blank (`d 4 rm`): `COMAND(2:3) = COMARG(1:2)`, the
/// argument's first two characters blanked and the rest stripped.
fn control_digits(com: &mut [u8], arg: &mut Vec<u8>) {
    if com.len() >= 3 && &com[..2] == b"D " {
        let mut a = arg.clone();
        a.resize(80, b' ');
        com[1] = a[0];
        com[2] = a[1];
        a[0] = b' ';
        a[1] = b' ';
        *arg = strip(&a);
    }
}

/// `STRIP`: leading and trailing blanks off.
fn strip(b: &[u8]) -> Vec<u8> {
    let start = b.iter().position(|&c| c != b' ').unwrap_or(b.len());
    let end = b.iter().rposition(|&c| c != b' ').map_or(start, |e| e + 1);
    b[start..end].to_vec()
}

/// `INDEX(s, ' ') - 1`, or `len` when there is no blank (or it is first).
fn key_length(s: &[u8], len: usize) -> usize {
    match s.iter().position(|&c| c == b' ') {
        Some(k) if k > 0 => k,
        _ => len,
    }
}

/// OPER's variable commands (`CONSET`): when `com` is a variable's key,
/// set the constraint that drives it, from the argument (`a c 0.5`) or a
/// menu, and the constraint's value, from the argument or asked. Returns
/// `false` when `com` is no variable's key.
// Ported from AVL 3.52 aoper.f: CONSET
fn conset<'i>(
    cx: &mut OperContext<'_>,
    com: &str,
    arg: &str,
    lines: &mut impl Iterator<Item = &'i str>,
    out: &mut Vec<u8>,
) -> Result<bool, OperStop> {
    let n = names(cx.file);
    let ir = *cx.irun - 1;
    let mut com = com.as_bytes().to_vec();
    com.resize(4, b' ');
    let mut arg = arg.as_bytes().to_vec();
    control_digits(&mut com, &mut arg);
    let kc = key_length(&com, 4);
    let Some(iv) = n.varkey.iter().position(|k| {
        let kv = key_length(k, 12);
        kc == kv && com[..kc] == k[..kv]
    }) else {
        return Ok(false);
    };
    // Label 16: find the constraint key in the argument, or ask.
    let (ic, kc) = loop {
        arg.make_ascii_uppercase();
        let mut padded = arg.clone();
        padded.resize(80, b' ');
        let kc = key_length(&padded, 80).min(3);
        if let Some(ic) = n.conkey.iter().position(|k| padded[..kc] == k[..kc]) {
            break (ic, kc);
        }
        out.extend_from_slice(
            b"\n       constraint            value     \n      - - - - - - - - - - - - - - - - -\n",
        );
        for (ic, (key, name)) in n.conkey.iter().zip(&n.connam).enumerate() {
            let arrow: &[u8] = if cx.tables.icon[ir][iv] == ic + 1 {
                b"->  "
            } else {
                b"    "
            };
            out.extend_from_slice(b"   ");
            out.extend_from_slice(arrow);
            out.extend_from_slice(key);
            out.extend_from_slice(b"  ");
            out.extend_from_slice(name);
            out.push(b'=');
            out.extend_from_slice(fortran_g(cx.tables.conval[ir][ic], 12, 4).as_bytes());
            out.push(b'\n');
        }
        out.extend_from_slice(b"\n      Select new  constraint,value  for ");
        out.extend_from_slice(&n.varnam[iv]);
        out.extend_from_slice(b"   c>  ");
        let line = lines.next().ok_or(OperStop::InputEnded)?;
        let (c2, a2) = askc_split(line);
        if c2 == "    " {
            return Ok(true);
        }
        let mut c2 = c2.into_bytes();
        let mut a2 = a2.into_bytes();
        control_digits(&mut c2, &mut a2);
        // COMARG = COMAND(1:3) // ' ' // COMARG, in 80 characters.
        let mut joined = c2[..3].to_vec();
        joined.push(b' ');
        joined.extend_from_slice(&a2);
        joined.truncate(80);
        arg = joined;
    };
    // Label 18.
    cx.tables.icon[ir][iv] = ic + 1;
    let mut padded = arg.clone();
    padded.resize(80, b' ');
    let rest = String::from_utf8_lossy(&padded[kc..]).into_owned();
    // A null field would read GETFLT's stale local value in AVL; VOLAR
    // asks instead.
    let given = getflt_fields(&rest, 1)
        .ok()
        .and_then(|f| f.first().and_then(|f| f.value));
    if let Some(v) = given {
        cx.tables.conval[ir][ic] = v;
        return Ok(true);
    }
    // Label 19: ask until READR's GETFLT reads the line.
    loop {
        out.extend_from_slice(b"\n Enter specified ");
        out.extend_from_slice(&n.connam[ic]);
        out.push(b':');
        out.extend_from_slice(fortran_g(cx.tables.conval[ir][ic], 12, 4).as_bytes());
        out.push(b'\n');
        let line = lines.next().ok_or(OperStop::InputEnded)?;
        let line: String = line.chars().take(80).collect();
        // READR: GETFLT of up to 40 numbers; a blank line or a null first
        // field keeps the value, any field that is not a number asks again.
        if let Ok(f) = getflt_fields(&line, 40) {
            if let Some(v) = f.first().and_then(|f| f.value) {
                cx.tables.conval[ir][ic] = v;
            }
            return Ok(true);
        }
    }
}

#[cfg(test)]
mod getfile_tests {
    use super::{OperStop, write_listing};

    fn write(path: &std::path::Path, answers: &[&str]) -> (Result<(), OperStop>, String) {
        let mut out = Vec::new();
        let mut lines = answers.iter().copied();
        let got = write_listing(path, b"new\n", "NOTE\n", &mut out, &mut lines);
        (got, String::from_utf8(out).unwrap())
    }

    /// T1877: GETFILE's write: a new file is created (and the note
    /// printed), an existing file asks Append/Overwrite/Cancel (A/a
    /// appends, O/o overwrites, anything else, also a blank, keeps the file
    /// and prints "* Data not written"), an ended input stops, and a name
    /// that cannot be opened prints "* Filename error *".
    #[test]
    fn getfile_writes_as_avl() {
        let dir = std::env::temp_dir().join(format!("volar-getfile-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let f = dir.join("listing.txt");
        let ask = "\n File exists.  Append/Overwrite/Cancel  (A/O/C)?  C\n";
        assert_eq!(write(&f, &[]), (Ok(()), "NOTE\n".to_string()));
        assert_eq!(std::fs::read(&f).unwrap(), b"new\n");
        for (answer, after, said) in [
            ("a", "new\nnew\n", "NOTE\n"),
            ("Append", "new\nnew\nnew\n", "NOTE\n"),
            ("o", "new\n", "NOTE\n"),
            ("c", "new\n", " * Data not written\n"),
            ("", "new\n", " * Data not written\n"),
            ("x", "new\n", " * Data not written\n"),
            ("Overwrite", "new\n", "NOTE\n"),
        ] {
            let (got, text) = write(&f, &[answer]);
            assert_eq!(got, Ok(()), "{answer}");
            assert_eq!(text, format!("{ask}{said}"), "{answer}");
            assert_eq!(std::fs::read_to_string(&f).unwrap(), after, "{answer}");
        }
        let (got, text) = write(&f, &[]);
        assert_eq!(got, Err(OperStop::InputEnded));
        assert_eq!(text, ask);
        let bad = dir.join("no-such-folder").join("x.txt");
        assert_eq!(
            write(&bad, &[]),
            (Ok(()), " * Filename error *\n".to_string())
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
