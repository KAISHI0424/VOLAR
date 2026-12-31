//! Text the MODE menu prints.

use volar_io::fortran_fmt::{fortran_f, fortran_g, fortran_i};
use volar_io::run::tables::{IPTOT, Parameter, UnitNames};
use volar_io::text::{byte_field, csv_number};

use crate::eigen::{MassParameter, Mode};
use crate::sysmat::{NSYS, je};

/// The parameters of MODE's run-case table, in its column order.
const COLUMNS: [Parameter; 15] = [
    Parameter::Alpha,
    Parameter::Beta,
    Parameter::Cl,
    Parameter::Cd0,
    Parameter::Bank,
    Parameter::Velocity,
    Parameter::Density,
    Parameter::TurnRadius,
    Parameter::LoadFactor,
    Parameter::XCg,
    Parameter::ZCg,
    Parameter::Mass,
    Parameter::Ixx,
    Parameter::Iyy,
    Parameter::Izz,
];

/// `text` in an `A9` field: its first 9 bytes, padded with blanks.
fn a9(text: &str) -> String {
    byte_field(text, 9)
}

/// MODE's run-case table (`RUNLST`): a blank line, the parameter names,
/// their units, then one row per run case of `parval` (`PARVAL(IP, IR)`
/// in [`Parameter::ALL`] order), marked `>` when it is run case
/// `selected` (from 1) or when `selected` is 0 (all cases).
// Ported from AVL 3.52 amode.f: RUNLST
pub fn run_list(parval: &[[f64; IPTOT]], units: &UnitNames, selected: usize) -> String {
    let mut out = String::from("  \n");
    let mut header = |first: &str, cell: &dyn Fn(Parameter) -> String| {
        out.push(' ');
        out.push_str(first);
        for p in COLUMNS {
            out.push(' ');
            out.push_str(&cell(p));
        }
        out.push('\n');
    };
    header("  run  ", &|p| a9(&String::from_utf8_lossy(&p.name())));
    header("       ", &|p| a9(&p.unit(units)));
    for (k, row) in parval.iter().enumerate() {
        let ir = k + 1;
        out.push(' ');
        out.push(if selected == ir || selected == 0 {
            '>'
        } else {
            ' '
        });
        out.push_str(&fortran_i(ir as i64, 3));
        out.push_str("  ");
        for p in COLUMNS {
            out.push_str(&fortran_g(row[p as usize], 10, 3));
        }
        out.push('\n');
    }
    out
}

/// `name` in an `A12` field: its first 12 bytes, padded with blanks; a name
/// that is not UTF-8 is Latin-1.
fn a12(name: &[u8]) -> String {
    if volar_io::text::latin1_widths() {
        return byte_field(&volar_io::text::bytes_text(name), 12);
    }
    let d = volar_io::text::decode(name);
    volar_io::text::with_latin1_widths(d.latin1, || byte_field(&d.text, 12))
}

/// The state-space matrices as MODE's `S` and `SC` commands print them
/// (`SYSSHO`): a blank line, the state and control names, then one row
/// per state of A and B in `G12.4`. The rows and columns of u, w, p, r, x
/// and z change sign (`USGN`), so AVL's x-aft, z-up states print as
/// forward and downward ones; R is not printed. `controls` are the
/// control names (`DNAME`), `b[i]` the row of B for state `i`.
// Ported from AVL 3.52 amode.f: SYSSHO
pub fn sys_text(a: &[[f64; NSYS]; NSYS], b: &[Vec<f64>], controls: &[&[u8]]) -> String {
    let mut usgn = [1.0f64; NSYS];
    for k in [je::U, je::W, je::P, je::R, je::X, je::Z] {
        usgn[k] = -1.0;
    }
    let mut out = String::from("\n ");
    out.push_str("     u         w         q        the   ");
    out.push_str("     v         p         r        phi   ");
    out.push_str("     x         y         z        psi   ");
    out.push_str(" |");
    if !controls.is_empty() {
        out.push_str("  ");
        for name in controls {
            out.push_str(&a12(name));
        }
    }
    out.push('\n');
    for i in 0..NSYS {
        out.push(' ');
        for j in 0..NSYS {
            out.push_str(&fortran_g(a[i][j] * usgn[i] * usgn[j], 12, 4));
        }
        if !controls.is_empty() {
            out.push_str("   ");
            for v in &b[i][..controls.len()] {
                out.push_str(&fortran_g(v * usgn[i], 12, 4));
            }
        }
        out.push('\n');
    }
    out
}

/// What [`read_sys_text`] read: the control names and the matrices in
/// AVL's axes (as [`sys_text`] takes them).
#[derive(Debug, Clone, PartialEq)]
pub struct SysText {
    /// The control names (`DNAME`, trailing blanks dropped).
    pub controls: Vec<String>,
    /// A, row by row.
    pub a: [[f64; NSYS]; NSYS],
    /// B, one row per state, one value per control.
    pub b: Vec<Vec<f64>>,
}

/// Why [`read_sys_text`] refused a text: the 1-based line and what was
/// wrong there.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SysTextError {
    /// The line (from 1; one past the last for a text that ends early).
    pub line: usize,
    /// What was wrong.
    pub message: String,
}

impl std::fmt::Display for SysTextError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "line {}: {}", self.line, self.message)
    }
}

impl std::error::Error for SysTextError {}

/// A `G12.4` field as Fortran prints it: a plain number, or one whose
/// exponent of three digits lost its `E` (`0.1000-100`).
fn g_field(field: &str) -> Option<f64> {
    let t = field.trim();
    if let Ok(v) = t.parse::<f64>() {
        return Some(v);
    }
    let k = t.rfind(['+', '-']).filter(|&k| k > 0)?;
    format!("{}E{}", &t[..k], &t[k..]).parse().ok()
}

/// Reads the text of MODE's `S` and `SC` commands (and of the files they
/// write) back: the header line of state names and control names (`A12`
/// each after ` |  `), then one row per state of A (12 `G12.4` fields
/// after one blank) and B (one `G12.4` field per control after three
/// blanks), the `USGN` sign changes undone, so [`sys_text`] of the result
/// prints the same text. Leading blank lines are skipped; text after the
/// 12 rows is left alone. Values are as printed (4 significant digits).
///
/// # Errors
/// [`SysTextError`] when the header is missing or not `SYSSHO`'s, a row
/// is missing or too short or too long, or a field is not a number.
// Ported from AVL 3.52 amode.f: SYSSHO (read back)
pub fn read_sys_text(text: &str) -> Result<SysText, SysTextError> {
    let err = |line: usize, message: String| SysTextError { line, message };
    let lines: Vec<&str> = text.lines().collect();
    let Some(h) = lines.iter().position(|l| !l.trim().is_empty()) else {
        return Err(err(lines.len() + 1, "no header line of state names".into()));
    };
    let head = sys_text(&[[0.0; NSYS]; NSYS], &[], &[]);
    let names = head.lines().nth(1).expect("sys_text's header");
    let header = lines[h];
    let Some(rest) = header.strip_prefix(names) else {
        return Err(err(
            h + 1,
            "not the header line of MODE's system text (u w q the v p r phi x y z psi |)".into(),
        ));
    };
    let controls: Vec<String> = if rest.is_empty() {
        Vec::new()
    } else {
        let Some(tail) = rest.strip_prefix("  ") else {
            return Err(err(h + 1, "control names must follow \" |  \"".into()));
        };
        let bytes: Vec<char> = tail.chars().collect();
        bytes
            .chunks(12)
            .map(|c| c.iter().collect::<String>().trim_end().to_string())
            .collect()
    };
    let nc = controls.len();
    let mut usgn = [1.0f64; NSYS];
    for k in [je::U, je::W, je::P, je::R, je::X, je::Z] {
        usgn[k] = -1.0;
    }
    let mut a = [[0.0; NSYS]; NSYS];
    let mut b = vec![vec![0.0; nc]; NSYS];
    let width = 1 + 12 * NSYS + if nc > 0 { 3 + 12 * nc } else { 0 };
    for i in 0..NSYS {
        let k = h + 1 + i;
        let Some(row) = lines.get(k) else {
            return Err(err(k + 1, format!("row {} of {NSYS} is missing", i + 1)));
        };
        let chars: Vec<char> = row.chars().collect();
        if chars.len() != width {
            return Err(err(
                k + 1,
                format!(
                    "row {} has {} characters, not {width} ({NSYS} states and {nc} controls)",
                    i + 1,
                    chars.len()
                ),
            ));
        }
        let field = |start: usize| -> Result<f64, SysTextError> {
            let f: String = chars[start..start + 12].iter().collect();
            g_field(&f).ok_or_else(|| err(k + 1, format!("{:?} is not a number", f.trim())))
        };
        for j in 0..NSYS {
            a[i][j] = field(1 + 12 * j)? * usgn[i] * usgn[j];
        }
        for (c, v) in b[i].iter_mut().enumerate() {
            *v = field(1 + 12 * NSYS + 3 + 12 * c)? * usgn[i];
        }
    }
    Ok(SysText { controls, a, b })
}

/// The eigenmodes of run case `ir` (from 1) as MODE prints them after `N`
/// (`EIGLST`): a blank line, `Run case`, the 40-byte run-case title, then
/// per mode a blank line, its eigenvalue (`G14.6`) and four lines of its
/// eigenvector (u v x, w p y, q r z, the phi psi; the first two columns
/// `F11.4`, the third `G12.4`). The vectors print as `modes` hold them, so
/// their scale is the caller's (AVL prints EISPACK's unscaled vectors).
// Ported from AVL 3.52 amode.f: EIGLST
pub fn mode_list(ir: usize, title: &str, modes: &[Mode]) -> String {
    let mut out = format!(
        "\n Run case{}:  {}\n",
        fortran_i(ir as i64, 3),
        byte_field(title, 40)
    );
    let rows = [
        [("u  ", je::U), ("v  ", je::V), ("x  ", je::X)],
        [("w  ", je::W), ("p  ", je::P), ("y  ", je::Y)],
        [("q  ", je::Q), ("r  ", je::R), ("z  ", je::Z)],
        [("the", je::TH), ("phi", je::PH), ("psi", je::PS)],
    ];
    for (k, m) in modes.iter().enumerate() {
        out.push_str(&format!(
            "\n  mode{}:{}{}\n",
            fortran_i(k as i64 + 1, 2),
            fortran_g(m.value.re, 14, 6),
            fortran_g(m.value.im, 14, 6)
        ));
        for row in &rows {
            out.push(' ');
            for (c, (label, j)) in row.iter().enumerate() {
                let v = m.vector[*j];
                out.push_str(label);
                out.push(':');
                if c < 2 {
                    out.push_str(&fortran_f(v.re, 11, 4));
                    out.push_str(&fortran_f(v.im, 11, 4));
                    out.push_str("      ");
                } else {
                    out.push_str(&fortran_g(v.re, 12, 4));
                    out.push_str(&fortran_g(v.im, 12, 4));
                }
            }
            out.push('\n');
        }
    }
    out
}

/// A run case's modes as a table for people: one line per mode with its
/// name, eigenvalue, natural frequency, damping ratio, period and time to
/// half or double amplitude (`-` where a mode has none). Not in AVL; the
/// table `volar modes` and the GUI show. `infos` are the modes' names and
/// time scales (as [`crate::names::mode_infos`] gives them), in the order
/// of `modes`.
///
/// # Panics
/// When `modes` and `infos` differ in length.
#[must_use]
pub fn mode_summary(
    ir: usize,
    title: &str,
    modes: &[Mode],
    infos: &[crate::names::ModeInfo],
) -> String {
    summary_table(ir, title, modes, infos, None)
}

/// [`mode_summary`] with one more column, `condition`: each eigenvalue's
/// condition number (as [`crate::eigen::condition_numbers`] gives them,
/// in the order of `modes`), how far it may move per unit change of A.
/// The other columns are [`mode_summary`]'s, unchanged.
///
/// # Panics
/// When `modes`, `infos` and `conditions` differ in length.
#[must_use]
pub fn mode_summary_with_conditions(
    ir: usize,
    title: &str,
    modes: &[Mode],
    infos: &[crate::names::ModeInfo],
    conditions: &[f64],
) -> String {
    assert_eq!(
        modes.len(),
        conditions.len(),
        "one condition number per mode"
    );
    summary_table(ir, title, modes, infos, Some(conditions))
}

fn summary_table(
    ir: usize,
    title: &str,
    modes: &[Mode],
    infos: &[crate::names::ModeInfo],
    conditions: Option<&[f64]>,
) -> String {
    assert_eq!(modes.len(), infos.len(), "one info per mode");
    let mut out = format!(" Run case {ir}: {title}\n");
    out.push_str(&format!(
        "   {:<13}{:>12}{:>12}{:>12}{:>10}{:>12}{:>12}{:>12}",
        "mode", "real", "imag", "freq rad/s", "damping", "period s", "t half s", "t double s"
    ));
    if conditions.is_some() {
        out.push_str(&format!("{:>12}", "condition"));
    }
    out.push('\n');
    let opt = |v: Option<f64>| v.map_or_else(|| format!("{:>12}", "-"), |x| format!("{x:>12.4e}"));
    for (k, (m, i)) in modes.iter().zip(infos).enumerate() {
        // T3098: a mode at exactly zero has no damping ratio (0/0).
        let damping = if i.damping_ratio.is_nan() {
            "-".to_string()
        } else {
            format!("{:.4}", i.damping_ratio)
        };
        out.push_str(&format!(
            "   {:<13}{:>12.4e}{:>12.4e}{:>12.4e}{:>10}{}{}{}",
            i.name.label(),
            m.value.re,
            m.value.im,
            i.natural_frequency,
            damping,
            opt(i.period),
            opt(i.time_to_half),
            opt(i.time_to_double)
        ));
        if let Some(c) = conditions {
            out.push_str(&format!("{:>12.4e}", c[k]));
        }
        out.push('\n');
    }
    out
}

/// A report of each mode's `n` leading stability derivatives
/// ([`crate::eigen::top_sensitivities`] of `table`): for each, the
/// eigenvalue change per unit derivative and, for a complex mode, the
/// damping-ratio and natural-frequency changes ([`crate::eigen::damping_change`]).
/// Numbers in `{:.4e}` form, 13 columns wide. A VOLAR addition.
///
/// # Panics
/// When `modes`, `infos` and the table's rows differ in length.
#[must_use]
pub fn sensitivity_report(
    modes: &[Mode],
    infos: &[crate::names::ModeInfo],
    table: &[(crate::eigen::Derivative, Vec<crate::eigen::Eigenvalue>)],
    n: usize,
) -> String {
    report(modes, infos, table, n, false)
}

/// [`sensitivity_report`] with one block per conjugate pair (its mode of
/// positive imaginary part) and one per real mode; each block as
/// [`sensitivity_report`] prints it, mode numbers unchanged.
///
/// # Panics
/// As [`sensitivity_report`].
#[must_use]
pub fn sensitivity_report_pairs(
    modes: &[Mode],
    infos: &[crate::names::ModeInfo],
    table: &[(crate::eigen::Derivative, Vec<crate::eigen::Eigenvalue>)],
    n: usize,
) -> String {
    report(modes, infos, table, n, true)
}

fn report(
    modes: &[Mode],
    infos: &[crate::names::ModeInfo],
    table: &[(crate::eigen::Derivative, Vec<crate::eigen::Eigenvalue>)],
    n: usize,
    pairs_once: bool,
) -> String {
    assert_eq!(modes.len(), infos.len(), "one info per mode");
    let num = |x: f64| {
        let t = format!("{x:.4e}");
        format!("{t:>13}")
    };
    let mut out = format!(" Eigenvalue changes per unit derivative (top {n})\n");
    for (k, (m, info)) in modes.iter().zip(infos).enumerate() {
        if pairs_once && m.value.im < 0.0 {
            continue;
        }
        out.push_str(&format!(
            "\n mode {}: {} ({:.4e}, {:.4e})\n",
            k + 1,
            info.name.label(),
            m.value.re,
            m.value.im
        ));
        out.push_str(&format!(
            "   {:<10}{:>13}{:>13}",
            "derivative", "d real", "d imag"
        ));
        let complex = m.value.im != 0.0;
        if complex {
            out.push_str(&format!("{:>13}{:>13}", "d damping", "d freq"));
        }
        out.push('\n');
        for (d, e) in crate::eigen::top_sensitivities(table, k, n) {
            out.push_str(&format!("   {:<10}{}{}", d.name(), num(e.re), num(e.im)));
            if let Ok(c) = crate::eigen::damping_change(m.value, e) {
                out.push_str(&num(c.damping_ratio));
                out.push_str(&num(c.natural_frequency));
            }
            out.push('\n');
        }
    }
    out
}

/// The header of [`sensitivity_csv`].
pub const SENSITIVITY_CSV_HEADER: &str = "mode,name,derivative,d_real,d_imag,d_damping,d_freq";

/// One row of [`sensitivity_csv`], as [`read_sensitivity_csv`] reads it.
#[derive(Debug, Clone, PartialEq)]
pub struct SensitivityRow {
    /// The mode's number, from 1.
    pub mode: usize,
    /// The mode's name ([`crate::names::ModeName::label`]).
    pub name: String,
    /// The derivative's name ([`crate::eigen::Derivative::name`]).
    pub derivative: String,
    /// The eigenvalue's change per unit derivative.
    pub change: crate::eigen::Eigenvalue,
    /// The damping-ratio and natural-frequency changes; `None` for a real
    /// mode.
    pub damping: Option<crate::eigen::DampingChange>,
}

/// A sensitivity table as CSV ([`SENSITIVITY_CSV_HEADER`]): one row per
/// mode and derivative, modes in order and derivatives in the table's
/// order, numbers in Rust's shortest round-trip form, the damping columns
/// empty for a real mode. A VOLAR addition.
///
/// # Panics
/// When `modes`, `infos` and the table's rows differ in length.
#[must_use]
pub fn sensitivity_csv(
    modes: &[Mode],
    infos: &[crate::names::ModeInfo],
    table: &[(crate::eigen::Derivative, Vec<crate::eigen::Eigenvalue>)],
) -> String {
    assert_eq!(modes.len(), infos.len(), "one info per mode");
    let mut out = format!("{SENSITIVITY_CSV_HEADER}\n");
    for (k, (m, info)) in modes.iter().zip(infos).enumerate() {
        for (d, row) in table {
            let e = row[k];
            out.push_str(&format!(
                "{},{},{},{},{}",
                k + 1,
                info.name.label(),
                d.name(),
                csv_number(e.re),
                csv_number(e.im)
            ));
            match crate::eigen::damping_change(m.value, e) {
                Ok(c) => {
                    let [zeta, w] = [c.damping_ratio, c.natural_frequency].map(csv_number);
                    out.push_str(&format!(",{zeta},{w}\n"));
                }
                Err(_) => out.push_str(",,\n"),
            }
        }
    }
    out
}

/// Reads [`sensitivity_csv`]'s text back.
///
/// # Errors
/// [`SensitivityCsvError`]: the line of a wrong header or of a row that is
/// not seven fields, a mode number, two names and two (or four) numbers.
pub fn read_sensitivity_csv(text: &str) -> Result<Vec<SensitivityRow>, SensitivityCsvError> {
    let err = |line: usize, message: &str| SensitivityCsvError {
        line,
        message: message.to_string(),
    };
    let mut lines = text.lines();
    if lines.next().map(|l| l.trim_end_matches('\r')) != Some(SENSITIVITY_CSV_HEADER) {
        return Err(err(
            1,
            &format!("expected the header {SENSITIVITY_CSV_HEADER}"),
        ));
    }
    let mut rows = Vec::new();
    for (i, line) in lines.enumerate() {
        let n = i + 2;
        let f: Vec<&str> = line.trim_end_matches('\r').split(',').collect();
        if f.len() != 7 {
            return Err(err(n, &format!("expected 7 fields, found {}", f.len())));
        }
        let num = |t: &str| {
            t.parse::<f64>()
                .map_err(|_| err(n, &format!("not a number: {t:?}")))
        };
        let mode = f[0]
            .parse::<usize>()
            .ok()
            .filter(|&m| m > 0)
            .ok_or_else(|| err(n, &format!("not a mode number: {:?}", f[0])))?;
        if f[1].is_empty() || f[2].is_empty() {
            return Err(err(n, "empty name"));
        }
        let change = crate::eigen::Eigenvalue {
            re: num(f[3])?,
            im: num(f[4])?,
        };
        let damping = match (f[5], f[6]) {
            ("", "") => None,
            (z, w) => Some(crate::eigen::DampingChange {
                damping_ratio: num(z)?,
                natural_frequency: num(w)?,
            }),
        };
        rows.push(SensitivityRow {
            mode,
            name: f[1].to_string(),
            derivative: f[2].to_string(),
            change,
            damping,
        });
    }
    Ok(rows)
}

/// Why [`read_sensitivity_csv`] refused a text: the 1-based line and what
/// was wrong there.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SensitivityCsvError {
    /// The line, from 1.
    pub line: usize,
    /// What was wrong.
    pub message: String,
}

impl std::fmt::Display for SensitivityCsvError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "line {}: {}", self.line, self.message)
    }
}

impl std::error::Error for SensitivityCsvError {}

/// The header of [`sweep_sensitivity_csv`].
pub const SWEEP_SENSITIVITY_CSV_HEADER: &str = "state,track,name,derivative,d_real,d_imag";

/// One row of [`sweep_sensitivity_csv`], as [`read_sweep_sensitivity_csv`]
/// reads it.
#[derive(Debug, Clone, PartialEq)]
pub struct SweepSensitivityRow {
    /// The state, from 1.
    pub state: usize,
    /// The track ([`crate::eigen::track_modes`]), from 1.
    pub track: usize,
    /// The tracked mode's name at this state.
    pub name: String,
    /// The derivative's name.
    pub derivative: String,
    /// The eigenvalue's change per unit derivative.
    pub change: crate::eigen::Eigenvalue,
}

/// The sensitivity tables of a sweep ([`crate::eigen::sensitivity_sweep`])
/// as CSV ([`SWEEP_SENSITIVITY_CSV_HEADER`]), following the modes along
/// `order` ([`crate::eigen::track_modes`]): one row per state, track and
/// derivative, numbers in Rust's shortest round-trip form. `infos` holds
/// each state's [`crate::names::mode_infos`]. A VOLAR addition.
///
/// # Panics
/// When `states`, `order` and `infos` differ in length or a track index
/// is out of range.
#[must_use]
pub fn sweep_sensitivity_csv(
    states: &[crate::eigen::SweepSensitivities],
    order: &[Vec<usize>],
    infos: &[Vec<crate::names::ModeInfo>],
) -> String {
    assert_eq!(states.len(), order.len(), "one order per state");
    assert_eq!(states.len(), infos.len(), "one info list per state");
    let mut out = format!("{SWEEP_SENSITIVITY_CSV_HEADER}\n");
    for (s, ((st, o), inf)) in states.iter().zip(order).zip(infos).enumerate() {
        for (k, &j) in o.iter().enumerate() {
            for (d, row) in &st.table {
                out.push_str(&format!(
                    "{},{},{},{},{},{}\n",
                    s + 1,
                    k + 1,
                    inf[j].name.label(),
                    d.name(),
                    csv_number(row[j].re),
                    csv_number(row[j].im)
                ));
            }
        }
    }
    out
}

/// Reads [`sweep_sensitivity_csv`]'s text back.
///
/// # Errors
/// [`SensitivityCsvError`]: the line of a wrong header or of a row that is
/// not six fields, two numbers from 1, two names and two numbers.
pub fn read_sweep_sensitivity_csv(
    text: &str,
) -> Result<Vec<SweepSensitivityRow>, SensitivityCsvError> {
    let err = |line: usize, message: String| SensitivityCsvError { line, message };
    let mut lines = text.lines();
    if lines.next().map(|l| l.trim_end_matches('\r')) != Some(SWEEP_SENSITIVITY_CSV_HEADER) {
        return Err(err(
            1,
            format!("expected the header {SWEEP_SENSITIVITY_CSV_HEADER}"),
        ));
    }
    let mut rows = Vec::new();
    for (i, line) in lines.enumerate() {
        let n = i + 2;
        let f: Vec<&str> = line.trim_end_matches('\r').split(',').collect();
        if f.len() != 6 {
            return Err(err(n, format!("expected 6 fields, found {}", f.len())));
        }
        let index = |t: &str, what: &str| {
            t.parse::<usize>()
                .ok()
                .filter(|&v| v > 0)
                .ok_or_else(|| err(n, format!("not a {what} number: {t:?}")))
        };
        let num = |t: &str| {
            t.parse::<f64>()
                .map_err(|_| err(n, format!("not a number: {t:?}")))
        };
        let (state, track) = (index(f[0], "state")?, index(f[1], "track")?);
        if f[2].is_empty() || f[3].is_empty() {
            return Err(err(n, "empty name".to_string()));
        }
        rows.push(SweepSensitivityRow {
            state,
            track,
            name: f[2].to_string(),
            derivative: f[3].to_string(),
            change: crate::eigen::Eigenvalue {
                re: num(f[4])?,
                im: num(f[5])?,
            },
        });
    }
    Ok(rows)
}

/// A table of [`crate::eigen::stability_margin`] for all 36 force and
/// moment derivatives over one range of `scales`: derivative, its value,
/// the scale and value where a mode first crosses neutral stability, the
/// mode's frequency there, `unstable` or `stable` for the side it
/// crosses to and the mode's name (T3832), or `none` when nothing crosses; when the number of modes
/// changes along the range (a mode drops under AVL's size filter) and
/// nothing leads across, the row says at which scale instead. Below them the
/// same for the mass and the principal inertias ([`MARGIN_MASSES`], T3834), over
/// the scales above zero, as there is no motion without a mass. Numbers in
/// `{:.4e}` form, 13 columns wide. A VOLAR addition.
///
/// # Errors
/// The first state SYSMAT or the eigensolver refuses
/// ([`crate::eigen::MarginError::State`]).
pub fn margin_table(
    inp: &crate::sysmat::SysInputs,
    scales: &[f64],
) -> Result<String, crate::eigen::MarginError> {
    let num = |x: f64| {
        let t = format!("{x:.4e}");
        format!("{t:>13}")
    };
    let mut out = String::from(" Neutral-stability margins (derivative times scale)\n");
    out.push_str(&format!(
        "   {:<10}{:>13}{:>13}{:>13}{:>13}  {:<8}  {}\n",
        "derivative", "value", "scale", "at value", "freq", "turns", "mode"
    ));
    let positive = above_zero(scales);
    let of_mass = |(p, name): (MassParameter, &'static str)| {
        let m = crate::eigen::mass_margin_by(inp, p, &positive, false).map(|(m, _)| m);
        (name.to_string(), inp.parval[p.index()], m, &positive[..])
    };
    let rows = crate::eigen::Derivative::all()
        .into_iter()
        .map(|d| {
            let m = crate::eigen::stability_margin(inp, d, scales);
            (d.name(), derivative_value(inp, d), m, scales)
        })
        .chain(MARGIN_MASSES.into_iter().map(of_mass));
    for (name, value, margin, scales) in rows {
        out.push_str(&format!("   {name:<10}{}", num(value)));
        match margin {
            Err(crate::eigen::MarginError::Tracking(e)) => out.push_str(&format!(
                "  untracked: scale {} has {} modes, not {}\n",
                num(scales[e.index]).trim(),
                e.found,
                e.expected
            )),
            Err(e) => return Err(e),
            Ok(Some(m)) => out.push_str(&format!(
                "{}{}{}  {:<8}  {}\n",
                num(m.scale),
                num(m.value),
                num(m.frequency),
                if m.destabilizing {
                    "unstable"
                } else {
                    "stable"
                },
                m.mode.map_or("-", crate::names::ModeName::label)
            )),
            Ok(None) => out.push_str(&format!("{:>13}\n", "none")),
        }
    }
    Ok(out)
}

/// The mass and the principal inertias, whose rows follow the 36 derivatives'
/// in [`margin_table`], [`margin_rows`] and [`margin_csv`], with their names
/// there (T3834).
pub const MARGIN_MASSES: [(MassParameter, &str); 4] = [
    (MassParameter::Mass, "mass"),
    (MassParameter::Ixx, "Ixx"),
    (MassParameter::Iyy, "Iyy"),
    (MassParameter::Izz, "Izz"),
];

/// Those of `scales` that a mass can have.
fn above_zero(scales: &[f64]) -> Vec<f64> {
    scales.iter().copied().filter(|&s| s > 0.0).collect()
}

fn derivative_value(inp: &crate::sysmat::SysInputs, d: crate::eigen::Derivative) -> f64 {
    let of = if d.moment { &inp.cmtot_u } else { &inp.cftot_u };
    of[d.component][d.axis]
}

/// The header of [`margin_csv`].
pub const MARGIN_CSV_HEADER: &str =
    "derivative,value,scale,at_value,frequency,turns,mode,stop_scale";

/// One row of [`margin_csv`], as [`read_margin_csv`] reads it.
#[derive(Debug, Clone, PartialEq)]
pub struct MarginRow {
    /// The derivative's name, or that of a mass property ([`MARGIN_MASSES`]).
    pub derivative: String,
    /// Its value in the inputs.
    pub value: f64,
    /// The margin, if a mode crosses before the sweep ends or stops.
    pub margin: Option<crate::eigen::StabilityMargin>,
    /// The scale where the mode count changed, if it did.
    pub stop: Option<f64>,
}

/// The scales of `volar modes --margins FROM,TO` (T3126): 41, evenly apart,
/// in that order, both ends exact.
#[must_use]
pub fn margin_scales((from, to): (f64, f64)) -> Vec<f64> {
    let at = |k: i32| {
        let t = f64::from(k) / 40.0;
        from * (1.0 - t) + to * t
    };
    (0..=40).map(at).collect()
}

/// The 36 derivatives' margins ([`crate::eigen::stability_margin_until_drop`]
/// over `scales`), in the order of [`crate::eigen::Derivative::all`], then the
/// mass properties' of [`MARGIN_MASSES`] ([`crate::eigen::mass_margin`] over
/// the scales above zero, T3834). A VOLAR addition.
///
/// # Errors
/// The first state SYSMAT or the eigensolver refuses.
pub fn margin_rows(
    inp: &crate::sysmat::SysInputs,
    scales: &[f64],
) -> Result<Vec<MarginRow>, crate::eigen::MarginError> {
    let row = |d: crate::eigen::Derivative| {
        let (margin, stop) = crate::eigen::stability_margin_until_drop(inp, d, scales)?;
        Ok(MarginRow {
            derivative: d.name(),
            value: derivative_value(inp, d),
            margin,
            stop,
        })
    };
    let positive = above_zero(scales);
    let of_mass = |(p, name): (MassParameter, &str)| {
        let (margin, stop) = crate::eigen::mass_margin(inp, p, &positive)?;
        Ok(MarginRow {
            derivative: name.to_string(),
            value: inp.parval[p.index()],
            margin,
            stop,
        })
    };
    crate::eigen::Derivative::all()
        .into_iter()
        .map(row)
        .chain(MARGIN_MASSES.into_iter().map(of_mass))
        .collect()
}

/// [`margin_rows`] as CSV ([`MARGIN_CSV_HEADER`]): `turns` is `unstable` or
/// `stable`, `mode` the crossing mode's [`crate::names::ModeName::label`], empty cells where no mode crosses or the count never changes;
/// numbers in Rust's shortest round-trip form. A VOLAR addition.
///
/// # Errors
/// The first state SYSMAT or the eigensolver refuses.
pub fn margin_csv(
    inp: &crate::sysmat::SysInputs,
    scales: &[f64],
) -> Result<String, crate::eigen::MarginError> {
    let mut out = format!("{MARGIN_CSV_HEADER}\n");
    for r in margin_rows(inp, scales)? {
        let cells = match r.margin {
            Some(m) => format!(
                "{},{},{},{},{}",
                csv_number(m.scale),
                csv_number(m.value),
                csv_number(m.frequency),
                if m.destabilizing {
                    "unstable"
                } else {
                    "stable"
                },
                m.mode.map_or("", crate::names::ModeName::label)
            ),
            None => ",,,,".to_string(),
        };
        let stop = r.stop.map_or(String::new(), |s| s.to_string());
        out.push_str(&format!(
            "{},{},{cells},{stop}\n",
            r.derivative,
            csv_number(r.value)
        ));
    }
    Ok(out)
}

/// Reads [`margin_csv`]'s text back.
///
/// # Errors
/// [`SensitivityCsvError`]: the line of a wrong header or of a row that is
/// not eight fields, a name, a number, five margin cells (all empty, or
/// three numbers, `unstable` or `stable` and a mode's name or nothing) and an empty or numeric stop.
pub fn read_margin_csv(text: &str) -> Result<Vec<MarginRow>, SensitivityCsvError> {
    let err = |line: usize, message: String| SensitivityCsvError { line, message };
    let mut lines = text.lines();
    if lines.next().map(|l| l.trim_end_matches('\r')) != Some(MARGIN_CSV_HEADER) {
        return Err(err(1, format!("expected the header {MARGIN_CSV_HEADER}")));
    }
    let mut rows = Vec::new();
    for (i, line) in lines.enumerate() {
        let n = i + 2;
        let f: Vec<&str> = line.trim_end_matches('\r').split(',').collect();
        if f.len() != 8 {
            return Err(err(n, format!("expected 8 fields, found {}", f.len())));
        }
        let num = |t: &str| {
            t.parse::<f64>()
                .map_err(|_| err(n, format!("not a number: {t:?}")))
        };
        if f[0].is_empty() {
            return Err(err(n, "empty name".to_string()));
        }
        let margin = match (f[2], f[3], f[4], f[5], f[6]) {
            ("", "", "", "", "") => None,
            (s, v, w, t, name) => Some(crate::eigen::StabilityMargin {
                scale: num(s)?,
                value: num(v)?,
                frequency: num(w)?,
                destabilizing: match t {
                    "unstable" => true,
                    "stable" => false,
                    _ => return Err(err(n, format!("not unstable or stable: {t:?}"))),
                },
                mode: match crate::names::ModeName::from_label(name) {
                    None if !name.is_empty() => {
                        return Err(err(n, format!("not a mode's name: {name:?}")));
                    }
                    mode => mode,
                },
            }),
        };
        rows.push(MarginRow {
            derivative: f[0].to_string(),
            value: num(f[1])?,
            margin,
            stop: if f[7].is_empty() {
                None
            } else {
                Some(num(f[7])?)
            },
        });
    }
    Ok(rows)
}
