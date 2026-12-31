//! Names on `.run` constraint and parameter lines, matched as AVL's
//! `RUNGET` (`avl.f`) matches them (task T181).
//!
//! `RUNGET` copies the text before `->` into `VARN` and the text between
//! `->` and `=` into `CONN` (both `CHARACTER*12`), and the text before `=` of
//! a parameter line into `PARN` (`CHARACTER*8`), cutting longer text. It
//! strips leading and trailing blanks (not tabs) and takes the first table
//! entry that *contains* the name (`INDEX`): `a` finds `alpha`, `/2V` finds
//! `pb/2V`, and an empty name finds the first entry. Names are
//! case-sensitive.
//!
//! Because `PARN` holds only 8 characters, `visc CL_u` is cut to `visc CL_`
//! and sets `visc CL_a` (and `visc CM_u` sets `visc CM_a`): AVL cannot read
//! those two parameters from a `.run` file, and VOLAR does the same.

use super::tables::{Constraint, ICTOT, IPTOT, IVTOT, Parameter, Slot, Variable};

/// Length of `VARN` and `CONN`.
pub const VARN_LEN: usize = 12;
/// Length of `PARN`.
pub const PARN_LEN: usize = 8;

/// The name tables `RUNGET` searches: `VARNAM`, `CONNAM` and `PARNAM`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunNames {
    variables: Vec<[u8; 12]>,
    constraints: Vec<[u8; 12]>,
    parameters: [[u8; 10]; IPTOT],
    /// Whether the `.run` file's text was read as Latin-1: names are then
    /// matched on the file's own bytes (each character one byte), as AVL
    /// matches them (T233).
    latin1: bool,
}

/// Fortran `INDEX(hay, needle) != 0`; an empty needle is found at 1.
fn contains(hay: &[u8], needle: &[u8]) -> bool {
    needle.is_empty() || hay.windows(needle.len()).any(|w| w == needle)
}

/// Assign `text` to a `CHARACTER*n` variable and `STRIP` it: cut to `n`
/// bytes, then drop leading and trailing blanks.
fn cut_strip(text: &[u8], n: usize) -> &[u8] {
    let s = &text[..text.len().min(n)];
    let start = s.iter().position(|&c| c != b' ').unwrap_or(s.len());
    let end = s.iter().rposition(|&c| c != b' ').map_or(start, |e| e + 1);
    &s[start..end]
}

/// AVL's warning for a name not in its table, as it prints it
/// (`WRITE(*,*) 'Ignoring unrecognized <what>: ', NAME`), the name as text
/// the way the file was read ([`super::lines::text_of`]).
fn warning(what: &str, name: &[u8], latin1: bool) -> String {
    format!(
        " Ignoring unrecognized {what}: {}",
        super::lines::text_of(name, latin1)
    )
}

impl RunNames {
    /// The tables for a model whose controls are named `controls` (AVL's
    /// `DNAME`, `CHARACTER*16`, in declaration order), as `PARSET` builds
    /// them: the controls follow the fixed variables and constraints.
    // Ported from AVL 3.52 avl.f: PARSET (VARNAM(IV) = DNAME(N), CONNAM(IC) = DNAME(N))
    pub fn new(controls: &[&[u8]]) -> Self {
        let mut variables: Vec<[u8; 12]> = Variable::ALL.iter().map(|v| v.name()).collect();
        let mut constraints: Vec<[u8; 12]> = Constraint::ALL.iter().map(|c| c.name()).collect();
        for name in controls {
            let mut d = [b' '; 16];
            let n = name.len().min(16);
            d[..n].copy_from_slice(&name[..n]);
            let mut c = [b' '; 12];
            c.copy_from_slice(&d[..12]);
            variables.push(c);
            constraints.push(c);
        }
        Self {
            variables,
            constraints,
            parameters: Parameter::ALL.map(|p| p.name()),
            latin1: false,
        }
    }

    /// The same tables for a `.run` file read as Latin-1 (`latin1`) or as
    /// UTF-8: the line pieces are then turned back into the file's bytes
    /// before they are cut and matched (T233).
    pub fn with_latin1(mut self, latin1: bool) -> Self {
        self.latin1 = latin1;
        self
    }

    /// A line piece as the file's bytes.
    fn raw(&self, text: &str) -> Vec<u8> {
        self.latin1
            .then(|| crate::text::latin1_bytes(text))
            .flatten()
            .unwrap_or_else(|| text.as_bytes().to_vec())
    }

    /// The variable named by the text before `->` (`LINE(1:KARR-1)`), or
    /// AVL's warning.
    // Ported from AVL 3.52 avl.f: RUNGET (VARN lookup)
    pub fn variable(&self, text: &str) -> Result<Slot<Variable>, String> {
        let raw = self.raw(text);
        let name = cut_strip(&raw, VARN_LEN);
        match self.variables.iter().position(|v| contains(v, name)) {
            Some(i) if i < IVTOT => Ok(Slot::Fixed(Variable::ALL[i])),
            Some(i) => Ok(Slot::Control(i - IVTOT + 1)),
            None => Err(warning("variable", name, self.latin1)),
        }
    }

    /// The constraint named by the text between `->` and `=`
    /// (`LINE(KARR+2:KEQU-1)`), or AVL's warning.
    pub fn constraint(&self, text: &str) -> Result<Slot<Constraint>, String> {
        let raw = self.raw(text);
        let name = cut_strip(&raw, VARN_LEN);
        match self.constraints.iter().position(|c| contains(c, name)) {
            Some(i) if i < ICTOT => Ok(Slot::Fixed(Constraint::ALL[i])),
            Some(i) => Ok(Slot::Control(i - ICTOT + 1)),
            None => Err(warning("constraint", name, self.latin1)),
        }
    }

    /// What a constraint line sets where that is not what it says (T3573):
    /// `flap -> flap` is read as `yawflap -> yawflap` when a control
    /// `yawflap` comes before `flap`, and `roll -> roll` as `roll -> Cl roll
    /// mom`. Only for a text that is a control's own name (as AVL keeps it,
    /// 12 bytes); a part of a name is an abbreviation. `None` for a line
    /// with a name that AVL does not know.
    pub fn read_as(&self, variable: &str, constraint: &str) -> Option<String> {
        let find = |table: &[[u8; 12]], controls: usize, text: &str| {
            let raw = self.raw(text);
            let name = cut_strip(&raw, VARN_LEN).to_vec();
            let found = table.iter().position(|v| contains(v, &name))?;
            let own = |v: &[u8; 12]| cut_strip(v, VARN_LEN) == name;
            let other = !own(&table[found]) && table[controls..].iter().any(own);
            Some((name, cut_strip(&table[found], VARN_LEN).to_vec(), other))
        };
        let var = find(&self.variables, IVTOT, variable)?;
        let con = find(&self.constraints, ICTOT, constraint)?;
        (var.2 || con.2).then(|| {
            let text = |b: &[u8]| super::lines::text_of(b, self.latin1);
            format!(
                "`{} -> {}` is read as `{} -> {}`: AVL 3.52 takes the first of its names that has \
                 the text in it",
                text(&var.0),
                text(&con.0),
                text(&var.1),
                text(&con.1)
            )
        })
    }

    /// The name of a constraint line that is a control's in the other
    /// encoding (T3846): the `.run` file is saved as Latin-1 and the `.avl`
    /// file as UTF-8, or the other way round, so that the same letters have
    /// other bytes and AVL ignores the line. For the first of the line's two
    /// names that AVL does not know; `None` when no control has it either way.
    pub fn in_other_encoding(&self, variable: &str, constraint: &str) -> Option<String> {
        let (text, table, controls) = if self.variable(variable).is_err() {
            (variable, &self.variables, IVTOT)
        } else if self.constraint(constraint).is_err() {
            (constraint, &self.constraints, ICTOT)
        } else {
            return None;
        };
        if text.is_ascii() {
            return None;
        }
        let other = if self.latin1 {
            text.as_bytes().to_vec()
        } else {
            crate::text::latin1_bytes(text)?
        };
        let name = cut_strip(&other, VARN_LEN);
        let known = table[controls..].iter().any(|v| contains(v, name));
        known.then(|| text.trim_matches(' ').to_string())
    }

    /// The number of the variable and of the constraint (from 0) that AVL
    /// finds for control `n` (from 0) by its own name, where they are not
    /// the control's own (T3573).
    ///
    /// # Panics
    /// When there is no control `n`.
    pub fn control_read_as(&self, n: usize) -> (Option<usize>, Option<usize>) {
        let find = |table: &[[u8; 12]], own: usize| {
            let name = cut_strip(&table[own], VARN_LEN);
            table
                .iter()
                .position(|v| contains(v, name))
                .filter(|&k| k != own)
        };
        (
            find(&self.variables, IVTOT + n),
            find(&self.constraints, ICTOT + n),
        )
    }

    /// The parameter named by the text before `=` (`LINE(1:KEQU-1)`), or
    /// AVL's warning.
    pub fn parameter(&self, text: &str) -> Result<Parameter, String> {
        let raw = self.raw(text);
        let name = cut_strip(&raw, PARN_LEN);
        match self.parameters.iter().position(|p| contains(p, name)) {
            Some(i) => Ok(Parameter::ALL[i]),
            None => Err(warning("parameter", name, self.latin1)),
        }
    }

    /// Both names of a constraint line: the variable is looked up first,
    /// so a line with two unknown names warns about the variable only.
    pub fn constraint_line(
        &self,
        variable: &str,
        constraint: &str,
    ) -> Result<(Slot<Variable>, Slot<Constraint>), String> {
        Ok((self.variable(variable)?, self.constraint(constraint)?))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn latin1_names_match_the_files_bytes() {
        let latin1 = RunNames::new(&[b"fl\xe9p"]).with_latin1(true);
        assert_eq!(latin1.variable(" fl\u{e9}p "), Ok(Slot::Control(1)));
        // UTF-8 bytes in the .avl file do not match a Latin-1 .run file.
        let utf8_avl = RunNames::new(&["fl\u{e9}p".as_bytes()]).with_latin1(true);
        assert_eq!(
            utf8_avl.variable("fl\u{e9}p"),
            Err(" Ignoring unrecognized variable: fl\u{e9}p".to_string())
        );
        let utf8 = RunNames::new(&["fl\u{e9}p".as_bytes()]);
        assert_eq!(utf8.constraint("fl\u{e9}p"), Ok(Slot::Control(1)));
        // PARN's 8 bytes: 8 Latin-1 characters, but only 4 two-byte UTF-8
        // characters.
        let t = RunNames::new(&[]).with_latin1(true);
        assert_eq!(
            t.parameter("\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}"),
            Err(format!(
                " Ignoring unrecognized parameter: {}",
                "\u{e9}".repeat(8)
            ))
        );
        assert_eq!(
            RunNames::new(&[]).parameter("\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}"),
            Err(format!(
                " Ignoring unrecognized parameter: {}",
                "\u{e9}".repeat(4)
            ))
        );
    }

    #[test]
    fn empty_name_finds_the_first_entry() {
        let t = RunNames::new(&[]);
        assert_eq!(t.variable("   "), Ok(Slot::Fixed(Variable::Alpha)));
        assert_eq!(t.constraint(""), Ok(Slot::Fixed(Constraint::Alpha)));
        assert_eq!(t.parameter(" "), Ok(Parameter::Alpha));
    }

    #[test]
    fn viscous_u_names_set_the_a_parameters() {
        let t = RunNames::new(&[]);
        assert_eq!(t.parameter(" visc CL_u "), Ok(Parameter::ViscClA));
        assert_eq!(t.parameter(" visc CM_u"), Ok(Parameter::ViscCmA));
        assert_eq!(t.parameter("visc CL_u"), Ok(Parameter::ViscClA));
    }

    #[test]
    fn controls_follow_the_fixed_entries() {
        let t = RunNames::new(&[b"flap", b"verylongcontrol1"]);
        assert_eq!(t.variable(" flap "), Ok(Slot::Control(1)));
        assert_eq!(t.constraint("verylongcontr"), Ok(Slot::Control(2)));
        // Cut to 12 characters, a longer name still finds the control.
        assert_eq!(t.variable("verylongcontrol1XYZ"), Ok(Slot::Control(2)));
        assert_eq!(
            t.variable("flaps"),
            Err(" Ignoring unrecognized variable: flaps".into())
        );
    }
}
