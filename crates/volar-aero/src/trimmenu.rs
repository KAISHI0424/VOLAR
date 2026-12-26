//! OPER's `C1` and `C2` commands (`TRMSET`, atrim.f): the menu that sets
//! a run case up for level or banked horizontal flight, or for a steady
//! pitch rate (looping flight), and changes its bank angle, CL, velocity,
//! mass, air density, gravity, turn radius, load factor, CG and `CDo`.
//! The setups themselves are `volar_io::run::flight`'s.
//!
//! VOLAR replays a session: it takes the input lines and returns AVL's
//! terminal text byte for byte (prompts included; input is not echoed),
//! with the run-case tables changed as AVL changes them.

use volar_io::fortran_fmt::fortran_g;
use volar_io::run::flight::{
    FlightReferences, level_flight, level_flight_recompute, looping_flight,
    looping_flight_recompute,
};
use volar_io::run::lines::NRMAX;
use volar_io::run::mass::MassValues;
use volar_io::run::read::RunTables;
use volar_io::run::tables::{Parameter, UnitNames};
use volar_io::text::byte_field;
use volar_io::userio::{askc_split, getflt_fields, getint_fields, read_reals};

/// Which `TRMSET` menu: `KTRIM`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrimKind {
    /// `C1`: level or banked horizontal flight (`KTRIM` = 1).
    Level,
    /// `C2`: steady pitch rate, looping flight (`KTRIM` = 2).
    Looping,
}

/// The input ended while `TRMSET` waited for a line (AVL stops with a
/// Fortran end-of-file error there).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InputEnded;

/// What `TRMSET` works on besides the input.
#[derive(Debug)]
pub struct TrimContext<'a> {
    /// The run cases.
    pub tables: &'a mut RunTables,
    /// `IRUN`: OPER's current run case (from 1), which `TRMSET` changes
    /// (its `IR` is OPER's `IRUN`).
    pub irun: &'a mut usize,
    /// `SREF`, `CREF`, `BREF`.
    pub refs: FlightReferences,
    /// The mass file's defaults and length unit (`MASINI`'s without one).
    pub mass: &'a MassValues,
    /// The unit names of the listing.
    pub units: &'a UnitNames,
}

/// A unit name as AVL prints it (`UNCHV(1:NUV)` ...): a blank name
/// prints as one blank.
fn unit(name: &str) -> &str {
    if name.trim().is_empty() { " " } else { name }
}

/// `TRMSET`'s menu for run case `ir` (label 10): the header (formats
/// 2000, 2005) and one line per parameter (format 2105), from the blank
/// line of format 2000's `/`.
// Ported from AVL 3.52 atrim.f: TRMSET (label 10)
#[must_use]
pub fn trim_listing(
    kind: TrimKind,
    ir: usize,
    nrun: usize,
    title: Option<&str>,
    p: &[f64],
    units: &UnitNames,
) -> String {
    let title = byte_field(title.unwrap_or(""), 40);
    let mut out = format!("\n     Setup of trimmed run case {ir}/{nrun}:  {title}\n");
    let v = |k: Parameter| p[k as usize];
    let (head, rows): (&str, Vec<(&str, Parameter, &str)>) = match kind {
        TrimKind::Level => (
            "(level or banked horizontal flight)",
            vec![
                ("B  bank angle = ", Parameter::Bank, "deg"),
                ("C  CL         = ", Parameter::Cl, " "),
                (
                    "V  velocity   = ",
                    Parameter::Velocity,
                    unit(&units.velocity),
                ),
                ("M  mass       = ", Parameter::Mass, unit(&units.mass)),
                ("D  air dens.  = ", Parameter::Density, unit(&units.density)),
                (
                    "G  grav.acc.  = ",
                    Parameter::Gravity,
                    unit(&units.acceleration),
                ),
                (
                    "   turn rad.  = ",
                    Parameter::TurnRadius,
                    unit(&units.length),
                ),
                ("   load fac.  = ", Parameter::LoadFactor, " "),
                ("X  X_cg       = ", Parameter::XCg, "Lunit"),
                ("Y  Y_cg       = ", Parameter::YCg, "Lunit"),
                ("Z  Z_cg       = ", Parameter::ZCg, "Lunit"),
            ],
        ),
        TrimKind::Looping => (
            "(steady pitch rate - looping flight)",
            vec![
                ("C  CL        = ", Parameter::Cl, " "),
                (
                    "V  velocity  = ",
                    Parameter::Velocity,
                    unit(&units.velocity),
                ),
                ("M  mass      = ", Parameter::Mass, unit(&units.mass)),
                ("D  air dens. = ", Parameter::Density, unit(&units.density)),
                (
                    "G  grav.acc. = ",
                    Parameter::Gravity,
                    unit(&units.acceleration),
                ),
                (
                    "R  turn rad. = ",
                    Parameter::TurnRadius,
                    unit(&units.length),
                ),
                ("L  load fac. = ", Parameter::LoadFactor, " "),
                ("X  X_cg      = ", Parameter::XCg, "Lunit"),
                ("Y  Y_cg      = ", Parameter::YCg, "Lunit"),
                ("Z  Z_cg      = ", Parameter::ZCg, "Lunit"),
            ],
        ),
    };
    out.push_str(&format!(
        "     {head}\n     =================================================\n"
    ));
    for (label, k, u) in rows {
        out.push_str(&format!("      {label}{}  {u}\n", fortran_g(v(k), 10, 4)));
    }
    out
}

/// A session's output and input.
struct Io<'o, 'i, I: Iterator<Item = &'i str>> {
    out: &'o mut String,
    input: &'o mut I,
}

impl<'i, I: Iterator<Item = &'i str>> Io<'_, 'i, I> {
    fn line(&mut self) -> Result<&'i str, InputEnded> {
        self.input.next().ok_or(InputEnded)
    }

    /// `WRITE(*,*) text`.
    fn say(&mut self, text: &str) {
        self.out.push(' ');
        self.out.push_str(text);
        self.out.push('\n');
    }

    fn lines(&mut self, lines: &[String]) {
        for l in lines {
            self.out.push_str(l);
            self.out.push('\n');
        }
    }

    /// `ASKR(prompt, value)`: a blank line keeps `value`; a line that is
    /// not a number asks again.
    fn askr(&mut self, prompt: &str, value: f64) -> Result<f64, InputEnded> {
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

/// A value command of the menu: (first letter, parameter, prompt, the
/// check's message, the parameters it clears in `C1`, in `C2`). `None`
/// for a kind: the command is refused there with that message.
type Command = (
    u8,
    Parameter,
    &'static str,
    Option<&'static str>,
    Result<&'static [Parameter], &'static str>,
    Result<&'static [Parameter], &'static str>,
);

const COMMANDS: [Command; 8] = [
    (
        b'B',
        Parameter::Bank,
        "      Enter bank angle",
        Some("    * Must have  -90 < bank < +90"),
        Ok(&[Parameter::Velocity]),
        Err("Bank angle not used for this trim case"),
    ),
    (
        b'C',
        Parameter::Cl,
        "      Enter CL",
        Some("    * Must have  CL > 0"),
        Ok(&[Parameter::Velocity, Parameter::TurnRadius]),
        Ok(&[Parameter::TurnRadius, Parameter::LoadFactor]),
    ),
    (
        b'V',
        Parameter::Velocity,
        "      Enter velocity",
        Some("    * Must have  V > 0"),
        Ok(&[Parameter::Cl]),
        Ok(&[Parameter::LoadFactor]),
    ),
    (
        b'M',
        Parameter::Mass,
        "      Enter mass",
        Some("    * Must have  m > 0"),
        Ok(&[Parameter::Velocity]),
        Ok(&[Parameter::TurnRadius, Parameter::LoadFactor]),
    ),
    (
        b'D',
        Parameter::Density,
        "      Enter air density",
        Some("    * Must have  rho > 0"),
        Ok(&[Parameter::Velocity]),
        Ok(&[Parameter::TurnRadius, Parameter::LoadFactor]),
    ),
    (
        b'G',
        Parameter::Gravity,
        "      Enter gravity",
        Some("    * Must have  g > 0"),
        Ok(&[Parameter::Velocity]),
        Ok(&[Parameter::LoadFactor]),
    ),
    (
        b'R',
        Parameter::TurnRadius,
        "      Enter turn radius",
        Some("    * Must have  R > 0"),
        Err("Turn radius not specifiable for this trim case"),
        Ok(&[Parameter::Cl, Parameter::LoadFactor]),
    ),
    (
        b'L',
        Parameter::LoadFactor,
        "      Enter load factor",
        Some("    * Must have  N > 0"),
        Err("Load factor not specifiable for this trim case"),
        Ok(&[Parameter::Velocity]),
    ),
];

/// The commands with no check and no recompute flags: (first letter,
/// parameter, prompt, the name in "setting new ... for run case").
const PLAIN: [(u8, Parameter, &str, &str); 4] = [
    (b'X', Parameter::XCg, "      Enter X_cg location", "x_cg"),
    (b'Y', Parameter::YCg, "      Enter Y_cg location", "y_cg"),
    (b'Z', Parameter::ZCg, "      Enter Z_cg location", "z_cg"),
    (b'P', Parameter::Cd0, "      Enter profile CDo", "CDo"),
];

/// Whether `TRMSET` refuses `value` for parameter `p`.
fn refused(p: Parameter, value: f64) -> bool {
    match p {
        Parameter::Bank => value <= -90.0 || value >= 90.0,
        _ => value <= 0.0,
    }
}

/// OPER's `C1` or `C2` menu, replayed line by line from its start (label
/// 100, the setup of the current run case) to the blank line that leaves
/// it; the terminal text is appended to `out`. As AVL:
///
/// - `B`, `C`, `V`, `M`, `D`, `G`, `R`, `L` set a value (from the line or
///   asked with `ASKR`; a refused value prints its message and is asked
///   for), clear the values the setup then computes again, and run the
///   setup's recompute (label 5); `B` in `C2`, and `R` and `L` in `C1`,
///   print their message and only the menu;
/// - `X`, `Y`, `Z`, `P` set the CG or `CDo` with "setting new ..." and run
///   the recompute;
/// - a doubled first letter (`BB 10`, `CLCL`) sets the value for every
///   run case, and the recompute runs over all of them;
/// - `+`, `-` and a number (out of range: "* Selected new run case is not
///   defined") change the run case as OPER's commands do, and the setup
///   starts again on it; `IRUN` follows (AVL passes it as `IR`), and `-`
///   does not keep `IRUNE` in range;
/// - `N` alone names the run case (asked when there is no argument);
///   any other command is "* Unrecognized parameter".
///
/// Where AVL's result is undefined VOLAR picks: an argument that is not a
/// number, or an empty field, counts as no argument (AVL reads a stale
/// value of its local array).
///
/// # Errors
/// [`InputEnded`] when the input ends while AVL waits for a line.
// Ported from AVL 3.52 atrim.f: TRMSET
pub fn trim_menu<'i>(
    kind: TrimKind,
    cx: &mut TrimContext<'_>,
    input: &mut impl Iterator<Item = &'i str>,
    out: &mut String,
) -> Result<(), InputEnded> {
    let mut io = Io { out, input };
    let nrmax = NRMAX as usize;
    let unitl = cx.mass.length_unit;
    // Label 100: the setup of the current case.
    let mut setup = true;
    loop {
        let t = &mut *cx.tables;
        let ir = *cx.irun;
        if setup {
            let k = ir - 1;
            let f = match kind {
                TrimKind::Level => level_flight,
                TrimKind::Looping => looping_flight,
            };
            let lines = f(
                &mut t.icon[k],
                &mut t.conval[k],
                &mut t.parval[k],
                ir,
                cx.refs,
                cx.mass,
            );
            io.lines(&lines);
        }
        setup = false;
        // Label 10: the menu.
        let text = trim_listing(
            kind,
            ir,
            t.nrun,
            t.titles[ir - 1].as_deref(),
            &t.parval[ir - 1],
            cx.units,
        );
        io.out.push_str(&text);
        io.out
            .push_str("\n     Enter parameter, value  (or  # - + N )   c>  ");
        let (mut com, carg) = askc_split(io.line()?);
        if com == "    " {
            return Ok(());
        }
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
                *cx.irun += 1;
            }
            setup = true;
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
                *cx.irun = (*cx.irun).min(t.nrun).max(1);
            }
            setup = true;
            continue;
        }
        // A number selects a run case (GETINT of the command).
        if !com.starts_with('T')
            && !com.starts_with('F')
            && let Ok(f) = getint_fields(&com, 1)
            && let Some(field) = f.first()
        {
            match field.value {
                #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
                Some(v) if v >= 1.0 && v <= t.nrun as f64 => {
                    *cx.irun = v as usize;
                    setup = true;
                }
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
        let (ir1, ir2) = if b[0] == b[1] {
            com.replace_range(1..2, " ");
            (1, t.nrun)
        } else if b[0..2] == b[2..4] {
            com.replace_range(2..4, "  ");
            (1, t.nrun)
        } else {
            (ir, ir)
        };
        let first = com.as_bytes()[0];
        let p_now = |p: Parameter| t.parval[ir - 1][p as usize];
        if let Some(&(_, p, prompt, check, level, looping)) = COMMANDS.iter().find(|c| c.0 == first)
        {
            let clears = match kind {
                TrimKind::Level => level,
                TrimKind::Looping => looping,
            };
            let clears = match clears {
                Ok(c) => c,
                Err(msg) => {
                    io.say(msg);
                    continue;
                }
            };
            let mut value = p_now(p);
            let mut from_arg = arg;
            loop {
                value = match from_arg {
                    Some(v) => v,
                    None => io.askr(prompt, value)?,
                };
                if !refused(p, value) {
                    break;
                }
                if let Some(m) = check {
                    io.say(m);
                }
                from_arg = None;
            }
            for jr in ir1..=ir2 {
                t.parval[jr - 1][p as usize] = value;
                for c in clears {
                    t.parval[jr - 1][*c as usize] = 0.0;
                }
            }
        } else if let Some(&(_, p, prompt, name)) = PLAIN.iter().find(|c| c.0 == first) {
            let value = match arg {
                Some(v) => v,
                None => io.askr(prompt, p_now(p))?,
            };
            for jr in ir1..=ir2 {
                t.parval[jr - 1][p as usize] = value;
                io.out
                    .push_str(&format!("     .. setting new {name} for run case{jr:>3}\n"));
            }
        } else if com == "N   " {
            if carg.trim_matches(' ').is_empty() {
                let title = byte_field(t.titles[ir - 1].as_deref().unwrap_or(""), 40);
                io.out
                    .push_str(&format!("\n Enter run case name:  {title}\n"));
                let l: String = io.line()?.chars().take(80).collect();
                if !l.trim_matches(' ').is_empty() {
                    let l: String = l.chars().take(40).collect();
                    t.titles[ir - 1] = Some(l.trim_end_matches(' ').to_string());
                }
            } else {
                let l: String = carg.chars().take(40).collect();
                t.titles[ir - 1] = Some(l.trim_end_matches(' ').to_string());
            }
        } else {
            io.say("     * Unrecognized parameter");
            continue;
        }
        // Label 5: the recompute over the changed cases.
        let mut lines = Vec::new();
        for jr in ir1..=ir2 {
            let k = jr - 1;
            let f = match kind {
                TrimKind::Level => level_flight_recompute,
                TrimKind::Looping => looping_flight_recompute,
            };
            f(
                &mut t.icon[k],
                &mut t.conval[k],
                &mut t.parval[k],
                jr,
                cx.refs,
                unitl,
                &mut lines,
            );
        }
        io.lines(&lines);
    }
}
