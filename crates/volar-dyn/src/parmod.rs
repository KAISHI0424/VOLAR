//! The `M` command of AVL's MODE and OPER menus (`PARMOD`): a run case's
//! mass, inertia, CG, flight and extra-derivative parameters, shown as a
//! list and changed by short commands, with the run-case commands `+`
//! (insert a copy), `-` (delete), a number (select) and `N` (name).
//!
//! VOLAR replays a session: it takes the input lines and returns AVL's
//! terminal text byte for byte (prompts included; input is not echoed),
//! with the run-case tables changed as AVL changes them.

use volar_io::fortran_fmt::fortran_g;
use volar_io::run::lines::NRMAX;
use volar_io::run::read::RunTables;
use volar_io::run::tables::{IPTOT, Parameter, UnitNames};
use volar_io::userio::{askc_split, getflt_fields, getint_fields, read_reals};

/// The run-case fraction `ir/nrun` that `CFRAC` builds for prompts.
// Ported from AVL 3.52 aoper.f: CFRAC
#[must_use]
pub fn run_fraction(ir: usize, nrun: usize) -> String {
    format!("{ir}/{nrun}")
}

/// One line of the parameter list: (command and label, parameter).
const LINES: [(&str, Parameter); 21] = [
    ("B  bank      = ", Parameter::Bank),
    ("E  elevation = ", Parameter::Elevation),
    ("MN Mach no.  = ", Parameter::Mach),
    ("V  velocity  = ", Parameter::Velocity),
    ("D  air dens. = ", Parameter::Density),
    ("G  grav.acc. = ", Parameter::Gravity),
    ("M  mass      = ", Parameter::Mass),
    ("IXX Ixx      = ", Parameter::Ixx),
    ("IYY Iyy      = ", Parameter::Iyy),
    ("IZZ Izz      = ", Parameter::Izz),
    ("IXY Ixy      = ", Parameter::Ixy),
    ("IYZ Iyz      = ", Parameter::Iyz),
    ("IZX Izx      = ", Parameter::Izx),
    ("X  X_cg      = ", Parameter::XCg),
    ("Y  Y_cg      = ", Parameter::YCg),
    ("Z  Z_cg      = ", Parameter::ZCg),
    ("CD CDo       = ", Parameter::Cd0),
    ("LA dCL_a     = ", Parameter::ViscClA),
    ("LU dCL_u     = ", Parameter::ViscClU),
    ("MA dCM_a     = ", Parameter::ViscCmA),
    ("MU dCM_u     = ", Parameter::ViscCmU),
];

/// A unit name as AVL prints it (`UNCHV(1:NUV)` ...): a blank name
/// prints as one blank.
fn unit(name: &str) -> &str {
    if name.trim().is_empty() { " " } else { name }
}

/// A run-case title in its 40-byte field (`RTITLE`); a title that
/// was never set prints as blanks.
fn title40(title: Option<&str>) -> String {
    volar_io::text::byte_field(title.unwrap_or(""), 40)
}

/// `PARMOD`'s list of run case `ir` (of `nrun`): the header with the
/// case's title, then one line per parameter (`6X, A, G10.4, 2X, A`).
/// Starts with the blank line of the header format's `/`.
// Ported from AVL 3.52 amode.f: PARMOD (formats 2000, 2105)
#[must_use]
pub fn parameter_listing(
    ir: usize,
    nrun: usize,
    title: Option<&str>,
    parval: &[f64; IPTOT],
    units: &UnitNames,
) -> String {
    let mut out = format!(
        "\n     Parameters of run case {}:  {}\n",
        run_fraction(ir, nrun),
        title40(title)
    );
    for (label, p) in LINES {
        let u = match p {
            Parameter::Bank | Parameter::Elevation => "deg",
            Parameter::Velocity => unit(&units.velocity),
            Parameter::Density => unit(&units.density),
            Parameter::Gravity => unit(&units.acceleration),
            Parameter::Mass => unit(&units.mass),
            Parameter::Ixx
            | Parameter::Iyy
            | Parameter::Izz
            | Parameter::Ixy
            | Parameter::Iyz
            | Parameter::Izx => unit(&units.inertia),
            Parameter::XCg | Parameter::YCg | Parameter::ZCg => "Lunit",
            _ => " ",
        };
        out.push_str(&format!(
            "      {label}{}  {u}\n",
            fortran_g(parval[p as usize], 10, 4)
        ));
    }
    out
}

/// Why a replayed `PARMOD` session stopped before its blank line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ParmodStop {
    /// The input ended while AVL waited for a line (AVL stops with a
    /// Fortran end-of-file error there).
    InputEnded,
    /// `MN` with an out-of-range Mach number on its own line: AVL checks
    /// the same value again and again and prints its message forever (the
    /// other commands reset the value's source and ask). VOLAR prints the
    /// message once and stops.
    MachLoop,
}

/// The run-case state `PARMOD` works on: the tables, and MODE's and OPER's
/// current run cases (`IRUNE`, `IRUN`), which `-` keeps in range.
#[derive(Debug)]
pub struct ParmodState<'a> {
    /// `PARVAL`, `RTITLE`, `ICON`, `CONVAL` and `NRUN`.
    pub tables: &'a mut RunTables,
    /// `IRUN` (1-based).
    pub irun: &'a mut usize,
    /// `IRUNE` (1-based).
    pub irune: &'a mut usize,
}

/// A session's output and input.
struct Io<'i, I: Iterator<Item = &'i str>> {
    out: String,
    input: I,
}

impl<'i, I: Iterator<Item = &'i str>> Io<'i, I> {
    fn line(&mut self) -> Result<&'i str, ParmodStop> {
        self.input.next().ok_or(ParmodStop::InputEnded)
    }

    /// `WRITE(*,*) text`.
    fn say(&mut self, text: &str) {
        self.out.push(' ');
        self.out.push_str(text);
        self.out.push('\n');
    }

    /// `ASKR(prompt, value)`: a blank line keeps `value`; a line that is
    /// not a number asks again.
    // Ported from AVL 3.52 userio.f: ASKR
    fn askr(&mut self, prompt: &str, value: f64) -> Result<f64, ParmodStop> {
        loop {
            self.out.push('\n');
            self.out.push_str(prompt);
            self.out.push_str("   r>  ");
            let l: String = self.line()?.chars().take(80).collect();
            if l.trim_matches(' ').is_empty() {
                return Ok(value);
            }
            if let Ok(f) = read_reals(&l, 1) {
                return Ok(f[0].value.unwrap_or(value));
            }
        }
    }
}

/// A value `PARMOD` refuses, with AVL's message.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ParameterError {
    /// Bank or elevation angle not between -90 and 90 degrees.
    Angle(Parameter, f64),
    /// Mach number below 0 or above 0.999.
    Mach(f64),
    /// Speed, mass, an inertia, density or gravity not above 0.
    NotPositive(Parameter, f64),
}

impl std::fmt::Display for ParameterError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Angle(p, _) => {
                let name = if *p == Parameter::Bank {
                    "bank"
                } else {
                    "elevation"
                };
                write!(f, "* Must have  -90 < {name} < +90")
            }
            Self::Mach(_) => write!(f, "* Must have 0 < Mach < 0.999"),
            Self::NotPositive(p, _) => {
                let name = match p {
                    Parameter::Velocity => "V",
                    Parameter::Mass => "m",
                    Parameter::Ixx => "Ixx",
                    Parameter::Iyy => "Iyy",
                    Parameter::Izz => "Izz",
                    Parameter::Density => "rho",
                    _ => "g",
                };
                write!(f, "* Must have  {name} > 0")
            }
        }
    }
}

impl std::error::Error for ParameterError {}

/// `PARMOD`'s check of a new value of `p`: bank and elevation strictly
/// between -90 and 90 degrees, Mach from 0 to 0.999, speed, mass, the
/// diagonal inertias, density and gravity above 0; any other parameter
/// takes any value. AVL's comparisons, so a NaN passes every check.
///
/// # Errors
/// The [`ParameterError`] AVL prints for the value.
// Ported from AVL 3.52 amode.f: PARMOD (value checks)
#[allow(clippy::manual_range_contains)]
pub fn check_parameter(p: Parameter, value: f64) -> Result<(), ParameterError> {
    match p {
        Parameter::Bank | Parameter::Elevation if value <= -90.0 || value >= 90.0 => {
            Err(ParameterError::Angle(p, value))
        }
        Parameter::Mach if value < 0.0 || value > 0.999 => Err(ParameterError::Mach(value)),
        Parameter::Velocity
        | Parameter::Mass
        | Parameter::Ixx
        | Parameter::Iyy
        | Parameter::Izz
        | Parameter::Density
        | Parameter::Gravity
            if value <= 0.0 =>
        {
            Err(ParameterError::NotPositive(p, value))
        }
        _ => Ok(()),
    }
}

/// Sets parameter `p` of run case `ir` (1-based), or of every run case
/// `1..=nrun` when `all_cases` (PARMOD's repeated key), after
/// [`check_parameter`].
///
/// # Errors
/// The check's error; nothing is changed then.
///
/// # Panics
/// When `ir` is 0 or past the tables.
// Ported from AVL 3.52 amode.f: PARMOD (setting a value)
pub fn set_parameter(
    tables: &mut RunTables,
    ir: usize,
    p: Parameter,
    value: f64,
    all_cases: bool,
) -> Result<(), ParameterError> {
    check_parameter(p, value)?;
    let (ir1, ir2) = if all_cases {
        (1, tables.nrun)
    } else {
        (ir, ir)
    };
    assert!(ir >= 1 && ir <= tables.parval.len(), "run case {ir}");
    for jr in ir1..=ir2 {
        tables.parval[jr - 1][p as usize] = value;
    }
    Ok(())
}

/// The parameter commands: (command, parameter, prompt).
const COMMANDS: [(&str, Parameter, &str); 21] = [
    ("B ", Parameter::Bank, "      Enter bank angle"),
    ("E ", Parameter::Elevation, "      Enter elevation angle"),
    ("MN", Parameter::Mach, "      Enter Mach number"),
    ("V ", Parameter::Velocity, "      Enter velocity"),
    ("M ", Parameter::Mass, "      Enter mass"),
    ("IXX", Parameter::Ixx, "      Enter Ixx"),
    ("IYY", Parameter::Iyy, "      Enter Iyy"),
    ("IZZ", Parameter::Izz, "      Enter Izz"),
    ("IXY", Parameter::Ixy, "      Enter Ixy"),
    ("IYZ", Parameter::Iyz, "      Enter Iyz"),
    ("IZX", Parameter::Izx, "      Enter Izx"),
    ("D ", Parameter::Density, "      Enter air density"),
    ("G ", Parameter::Gravity, "      Enter gravity"),
    ("X ", Parameter::XCg, "      Enter X_cg location"),
    ("Y ", Parameter::YCg, "      Enter Y_cg location"),
    ("Z ", Parameter::ZCg, "      Enter Z_cg location"),
    ("CD", Parameter::Cd0, "      Enter profile CDo"),
    ("LA", Parameter::ViscClA, "      Enter added CL_a"),
    ("LU", Parameter::ViscClU, "      Enter added CL_u"),
    ("MA", Parameter::ViscCmA, "      Enter added CM_a"),
    ("MU", Parameter::ViscCmU, "      Enter added CM_u"),
];

/// Replays `PARMOD(ire)` (`ire` 0 means run case 1) on `input`, one line
/// per item, until a blank command line returns to the menu. Returns
/// AVL's text and how the session ended.
///
/// AVL behaviour kept: a repeated command letter (`VV`, `IXXIXX` read as
/// `IXXI`... see below) sets the value for all run cases and says so,
/// even for a command it does not recognize; any command starting with
/// `N` names the run case; `-` deletes the current case but keeps its
/// index, so the list then shows e.g. run case `2/1` and later commands
/// change the stale case past the end; `ASKR` keeps the value on a blank
/// line and asks again on a line that is not a number.
///
/// Where AVL's result is undefined VOLAR picks: an argument that is not a
/// number, or an empty field (`,`), counts as no argument (AVL reads an
/// uninitialized value for the empty field); a number command made of an
/// empty field is "not defined".
// Ported from AVL 3.52 amode.f: PARMOD
pub fn parmod<'i>(
    state: &mut ParmodState<'_>,
    units: &UnitNames,
    ire: usize,
    input: impl IntoIterator<Item = &'i str>,
) -> (String, Result<(), ParmodStop>) {
    let mut io = Io {
        out: String::new(),
        input: input.into_iter(),
    };
    let r = session(state, units, ire, &mut io);
    (io.out, r)
}

fn session<'i, I: Iterator<Item = &'i str>>(
    st: &mut ParmodState<'_>,
    units: &UnitNames,
    ire: usize,
    io: &mut Io<'i, I>,
) -> Result<(), ParmodStop> {
    let mut ir = if ire == 0 { 1 } else { ire };
    let nrmax = NRMAX as usize;
    loop {
        let t = &*st.tables;
        let text = parameter_listing(
            ir,
            t.nrun,
            t.titles[ir - 1].as_deref(),
            &t.parval[ir - 1],
            units,
        );
        io.out.push_str(&text);
        io.out
            .push_str("\n     Enter parameter, value  (or  # - + N )   c>  ");
        let (mut com, carg) = askc_split(io.line()?);
        if com == "    " {
            return Ok(());
        }
        let t = &mut *st.tables;
        if com == "+   " {
            if t.nrun == nrmax {
                io.out.push('\n');
                io.say("* Run case array limit NRMAX reached");
            } else {
                t.nrun += 1;
                for jr in (ir + 1..=t.nrun).rev() {
                    t.copy_case(jr, jr - 1);
                }
                io.say("Initializing new run case from current one");
                ir += 1;
            }
            continue;
        }
        if com == "-   " {
            if t.nrun <= 1 {
                io.out.push('\n');
                io.say("* Cannot delete one remaining run case");
            } else {
                for jr in ir..t.nrun {
                    t.copy_case(jr, jr + 1);
                }
                t.nrun -= 1;
                *st.irun = (*st.irun).min(t.nrun).max(1);
                *st.irune = (*st.irune).min(t.nrun).max(1);
            }
            continue;
        }
        // A number selects a run case (GETINT of the command).
        if !com.starts_with('T')
            && !com.starts_with('F')
            && let Ok(f) = getint_fields(&com, 1)
            && let Some(field) = f.first()
        {
            let sel = field.value;
            match sel {
                #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
                Some(v) if v >= 1.0 && v <= t.nrun as f64 => ir = v as usize,
                _ => {
                    io.out.push('\n');
                    io.say("* Selected new run case is not defined");
                }
            }
            continue;
        }
        // The argument, if any (GETFLT of one number).
        let arg = match getflt_fields(&carg, 1) {
            Ok(f) => f.first().and_then(|x| x.value),
            Err(_) => None,
        };
        let b = com.as_bytes();
        let (repkey, ir1, ir2) = if b[0] == b[1] {
            com.replace_range(1..2, " ");
            (true, 1, t.nrun)
        } else if b[0..2] == b[2..4] {
            com.replace_range(2..4, "  ");
            (true, 1, t.nrun)
        } else {
            (false, ir, ir)
        };
        let found = COMMANDS.iter().find(|(c, ..)| com.starts_with(c));
        if let Some(&(_, p, prompt)) = found {
            let mut value = t.parval[ir - 1][p as usize];
            let mut from_arg = arg;
            loop {
                value = match from_arg {
                    Some(v) => v,
                    None => io.askr(prompt, value)?,
                };
                match check_parameter(p, value) {
                    Ok(()) => break,
                    Err(e) => {
                        io.say(&format!("    {e}"));
                        // The Mach command does not reset its source.
                        if p == Parameter::Mach && from_arg.is_some() {
                            return Err(ParmodStop::MachLoop);
                        }
                        from_arg = None;
                    }
                }
            }
            for jr in ir1..=ir2 {
                t.parval[jr - 1][p as usize] = value;
            }
        } else if com.starts_with('N') {
            if carg.trim().is_empty() {
                io.out.push_str(&format!(
                    "\n Enter run case name:  {}\n",
                    title40(t.titles[ir - 1].as_deref())
                ));
                let l: String = io.line()?.chars().take(80).collect();
                if !l.trim().is_empty() {
                    t.titles[ir - 1] = Some(l.chars().take(40).collect());
                }
            } else {
                t.titles[ir - 1] = Some(carg.chars().take(40).collect());
            }
        } else {
            io.say("     * Unrecognized parameter");
        }
        if repkey {
            io.say("      Value set for all run cases");
        }
    }
}

#[cfg(test)]
mod askr_tests {
    use super::{Io, ParmodStop};

    fn ask(lines: &[&'static str], value: f64) -> (Result<f64, ParmodStop>, String) {
        let mut io = Io {
            out: String::new(),
            input: lines.iter().copied(),
        };
        let got = io.askr("Enter mass", value);
        (got, io.out)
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
        let leaked: &'static str = Box::leak(past_80.into_boxed_str());
        assert_eq!(ask(&[leaked], 3.0).0, Ok(3.0));
        assert_eq!(
            ask(&["abc"], 3.0),
            (Err(ParmodStop::InputEnded), PROMPT.repeat(2))
        );
        assert_eq!(ask(&[], 3.0).0, Err(ParmodStop::InputEnded));
    }
}
