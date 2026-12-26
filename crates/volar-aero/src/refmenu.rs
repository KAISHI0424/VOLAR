//! OPER's `RE` command: the reference quantities (`SREF`, `CREF`, `BREF`,
//! the run case's moment reference point and `CDo`), shown and changed
//! item by item, replayed without solving.

use crate::options::read_one;
use volar_io::avl::AvlFile;
use volar_io::fortran_fmt::fortran_g;
use volar_io::run::read::RunTables;
use volar_io::run::tables::Parameter;
use volar_io::userio::{InputEnded, Item, askc_split, getflt_fields};

/// The values `RE` changes besides the run case's.
#[derive(Debug, Clone, PartialEq)]
pub struct References {
    /// `SREF`, `CREF`, `BREF` as the solver uses them.
    pub sref: f64,
    /// `CREF`.
    pub cref: f64,
    /// `BREF`.
    pub bref: f64,
    /// OPER's locals `XREF`, `YREF`, `ZREF`: what an asked value with a
    /// null answer stores, and what `Y` stores when its value is on the
    /// line (AVL's slip, see [`reference_menu`]). AVL leaves them unset;
    /// VOLAR starts them at 0.
    pub locals: [f64; 3],
    /// Whether a value that changes the solution was set (`LSOL` false).
    pub solution_stale: bool,
    /// Whether the reference point was set (`LSRD` false: the bodies'
    /// setup is built again, `volar_aero::exec::Session::set_reference`).
    pub body_setup_stale: bool,
}

impl References {
    /// The file's reference quantities as AVL uses them.
    #[must_use]
    pub fn new(file: &AvlFile) -> Self {
        let h = &file.header;
        Self {
            sref: h.sref_used(),
            cref: h.cref_used(),
            bref: h.bref_used(),
            locals: [0.0; 3],
            solution_stale: false,
            body_setup_stale: false,
        }
    }
}

/// `RE`'s listing (format 2090) for run case `irun` (from 1), from the
/// blank line of its `/`.
// Ported from AVL 3.52 aoper.f: OPER (command RE, format 2090)
#[must_use]
pub fn reference_listing(r: &References, tables: &RunTables, irun: usize) -> String {
    let p = &tables.parval[irun - 1];
    let g = |v: f64| fortran_g(v, 11, 5);
    format!(
        "\n ===========================\n  S ref: {}\n  C ref: {}\n  B ref: {}\n  X ref: {}\n  Y ref: {}\n  Z ref: {}\n CD ref: {}\n",
        g(r.sref),
        g(r.cref),
        g(r.bref),
        g(p[Parameter::XCg as usize]),
        g(p[Parameter::YCg as usize]),
        g(p[Parameter::ZCg as usize]),
        g(p[Parameter::Cd0 as usize]),
    )
}

/// OPER's `RE` menu on run case `irun`, replayed line by line from its
/// listing to the blank line that leaves it; the terminal text is
/// appended to `out`. Each item (`S`, `C`, `B`, `X`, `Y`, `Z`, `CD`) takes
/// its value from the line or asks "Enter new ...: " and reads it
/// list-directed (blank lines skipped, a bad value asked again, a null
/// value keeps the variable); `X`, `Y`, `Z`, `CD` store into the run case.
/// Anything else is "Item not recognized"; the listing follows every
/// command.
///
/// AVL's slip, kept: `Y` with its value on the line stores the value in
/// the local `ZREF` and the local `YREF` (unset in AVL, see
/// [`References::locals`]) in the run case. A null answer to an asked
/// `X`, `Y` or `Z` also stores the local. Where AVL's result is undefined
/// VOLAR picks: a null field as the argument (`x ,`) asks.
///
/// # Errors
/// [`InputEnded`] when the input ends while AVL waits for a line.
// Ported from AVL 3.52 aoper.f: OPER (command RE)
pub fn reference_menu<'i>(
    r: &mut References,
    tables: &mut RunTables,
    irun: usize,
    input: &mut impl Iterator<Item = &'i str>,
    out: &mut String,
) -> Result<(), InputEnded> {
    let k = irun - 1;
    loop {
        out.push_str(&reference_listing(r, tables, irun));
        out.push_str("\n Select item,value   c>  ");
        let (item, arg) = askc_split(input.next().ok_or(InputEnded)?);
        if item == "    " {
            return Ok(());
        }
        let given = getflt_fields(&arg, 1)
            .ok()
            .and_then(|f| f.first().and_then(|x| x.value));
        let b = item.as_bytes();
        // (what, the value the asked READ keeps on a null answer)
        let p = &mut tables.parval[k];
        let (what, slot): (&str, usize) = if b[0] == b'C' && b[1] == b'D' {
            ("Added CD0 profile drag", 0)
        } else {
            match b[0] {
                b'S' => ("reference area Sref", 1),
                b'C' => ("reference chord Cref", 2),
                b'B' => ("reference span Bref", 3),
                b'X' => ("reference Xref", 4),
                b'Y' => ("reference Yref", 5),
                b'Z' => ("reference Zref", 6),
                _ => {
                    out.push_str(" Item not recognized\n");
                    continue;
                }
            }
        };
        let current = match slot {
            0 => p[Parameter::Cd0 as usize],
            1 => r.sref,
            2 => r.cref,
            3 => r.bref,
            s => r.locals[s - 4],
        };
        let value = match given {
            Some(v) => v,
            None => loop {
                out.push_str(&format!(" Enter new {what}: "));
                match read_one(Item::Real, input) {
                    Ok(v) => break v.unwrap_or(current),
                    Err(None) => return Err(InputEnded),
                    Err(Some(())) => {}
                }
            },
        };
        match slot {
            0 => p[Parameter::Cd0 as usize] = value,
            1 => r.sref = value,
            2 => r.cref = value,
            3 => r.bref = value,
            s => {
                if s == 5 && given.is_some() {
                    // ZREF = RINP(1), then PARVAL(IPYCG) = YREF.
                    r.locals[2] = value;
                } else {
                    r.locals[s - 4] = value;
                }
                let ip = [Parameter::XCg, Parameter::YCg, Parameter::ZCg][s - 4];
                p[ip as usize] = r.locals[s - 4];
                r.body_setup_stale = true;
            }
        }
        if slot != 0 {
            r.solution_stale = true;
        }
    }
}
