//! Writing run cases as AVL's `RUNSAV` (`avl.f`) writes them: the `.run`
//! file AVL saves with `S` in the `OPER` menu (task T059).
//!
//! Per run case `IR` (1 to `NRUN`):
//!
//! ```text
//! (blank line)
//!  ---------------------------------------------
//!  Run case  1:  <RTITLE, 40 bytes>
//! (blank line)
//!  <VARNAM, 12> ->  <CONNAM, 12>=<CONVAL, G14.6>     one line per variable
//! (blank line)
//!  <PARNAM, 10>=<PARVAL, G14.6> <PARUNCH, 32>         one line per parameter
//! ```
//!
//! Two of AVL's arrays may hold values `RUNGET` never set, and VOLAR writes
//! what the reference AVL 3.52 build wrote for them (`tests/data/runsav/`):
//!
//! - a title no header set (`RTITLE` starts as zero bytes): 40 zero bytes;
//! - a variable no constraint line named (`ICON = 0`): `CONNAM(0)` and
//!   `CONVAL(0, IR)` lie outside AVL's arrays; that build printed 12 zero
//!   bytes and `0.00000`.

use super::names::RunNames;
use super::read::{RunGetError, RunTables, read_run_bytes};
use super::tables::{Constraint, ICTOT, IPTOT, IVTOT, Parameter, UnitNames, Variable};
use crate::fortran_fmt::fortran_g;

/// Bytes of `text` (as the file's bytes when `latin1`), cut or padded with
/// blanks to `n` (a Fortran `CHARACTER*n` assignment).
fn field(text: &[u8], n: usize) -> Vec<u8> {
    let mut f = text[..text.len().min(n)].to_vec();
    f.resize(n, b' ');
    f
}

/// Text as the bytes it stands for: each character one byte when the file
/// it came from was read as Latin-1 ([`crate::text::decode`]).
fn bytes_of(text: &str, latin1: bool) -> Vec<u8> {
    latin1
        .then(|| crate::text::latin1_bytes(text))
        .flatten()
        .unwrap_or_else(|| text.as_bytes().to_vec())
}

/// The `.run` file AVL's `RUNSAV` writes for `tables`, a model whose
/// controls are named `controls` (the `.avl` file's bytes, in AVL's order:
/// [`crate::avl::AvlFile::control_name_bytes`]), and the session's unit
/// names (`PARNSET`). `latin1` says the titles stand for Latin-1 bytes (a
/// `.run` file read as Latin-1, [`super::read::RunGetReport::latin1`]).
///
/// # Panics
/// If `tables` was made for a different number of controls.
// Ported from AVL 3.52 avl.f: RUNSAV
pub fn write_run(
    tables: &RunTables,
    controls: &[&[u8]],
    units: &UnitNames,
    latin1: bool,
) -> Vec<u8> {
    let n_var = IVTOT + controls.len();
    let mut out = Vec::new();
    // VARNAM / CONNAM: the fixed names, then DNAME(N) (16 bytes) cut to 12.
    let control_name = |n: usize| field(&field(controls[n], 16), 12);
    let var_name = |iv: usize| {
        if iv <= IVTOT {
            Variable::ALL[iv - 1].name().to_vec()
        } else {
            control_name(iv - IVTOT - 1)
        }
    };
    let con_name = |ic: usize| match ic {
        0 => vec![0; 12],
        ic if ic <= ICTOT => Constraint::ALL[ic - 1].name().to_vec(),
        ic => control_name(ic - ICTOT - 1),
    };
    for ir in 0..tables.nrun {
        assert_eq!(tables.icon[ir].len(), n_var, "one ICON per variable");
        out.extend_from_slice(b"\n ---------------------------------------------\n Run case");
        out.extend_from_slice(format!("{:>3}:  ", ir + 1).as_bytes());
        match &tables.titles[ir] {
            Some(t) => out.extend(field(&bytes_of(t, latin1), 40)),
            None => out.extend([0u8; 40]),
        }
        out.extend_from_slice(b"\n\n");
        for iv in 1..=n_var {
            let ic = tables.icon[ir][iv - 1];
            let value = if ic == 0 {
                0.0
            } else {
                tables.conval[ir][ic - 1]
            };
            out.push(b' ');
            out.extend(var_name(iv));
            out.extend_from_slice(b" ->  ");
            out.extend(con_name(ic));
            out.push(b'=');
            out.extend_from_slice(fortran_g(value, 14, 6).as_bytes());
            out.push(b'\n');
        }
        out.push(b'\n');
        for (ip, p) in Parameter::ALL.iter().enumerate().take(IPTOT) {
            out.push(b' ');
            out.extend_from_slice(&p.name());
            out.push(b'=');
            out.extend_from_slice(fortran_g(tables.parval[ir][ip], 14, 6).as_bytes());
            out.push(b' ');
            let unit = p.unit(units);
            let bytes = units.latin1.then(|| crate::text::latin1_bytes(&unit));
            out.extend(field(&bytes.flatten().unwrap_or(unit.into_bytes()), 32));
            out.push(b'\n');
        }
    }
    out
}

/// The lines of a run file that AVL reads as something else than `written`,
/// the tables it was made from ([`write_run`]), with their numbers (from 1)
/// and what happens there (T3575): controls whose names AVL finds inside
/// others' or splits its lines at. Empty for a file that reads back as it
/// was. A variable without a constraint has none after it either, so its line
/// is not one of them.
pub fn read_otherwise(
    bytes: &[u8],
    written: &RunTables,
    controls: &[&[u8]],
) -> Vec<(usize, String)> {
    let mut back = RunTables::zeroed(controls.len());
    let report = read_run_bytes(bytes, &RunNames::new(controls), &mut back);
    let line_of = |n: usize| bytes.split(|&b| b == b'\n').nth(n - 1).unwrap_or_default();
    let mut lines: Vec<(usize, String)> = report
        .warnings
        .iter()
        .filter(|w| !line_of(w.line).contains(&0))
        .map(|w| (w.line, w.message()))
        .collect();
    match report.error {
        Some(RunGetError::ReadError { line, text }) => lines.push((
            line,
            format!("AVL 3.52 can't read `{text}`, and takes no run case of the file"),
        )),
        Some(RunGetError::AvlCrash { line }) => {
            lines.push((line, "AVL 3.52 stops as it reads the line".to_string()));
        }
        None => {}
    }
    if !lines.is_empty() {
        return lines;
    }
    // What passes without a word: a control named `->`.
    let variables = IVTOT + controls.len();
    let case_lines = 5 + variables + IPTOT;
    for ir in 0..written.nrun {
        for iv in 0..variables {
            if written.icon[ir][iv] != back.icon[ir][iv] {
                lines.push((
                    ir * case_lines + 5 + iv,
                    "AVL 3.52 takes the line for another variable or constraint".to_string(),
                ));
            }
        }
    }
    lines
}
