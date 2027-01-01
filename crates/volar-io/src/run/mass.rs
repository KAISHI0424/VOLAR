//! Applying the mass file to run cases, as AVL's `MSET` command does it
//! (`MASPUT`, task T058).
//!
//! `MSET i` copies the session's mass properties (`RMASS0`, `RINER0`,
//! `XYZMASS0`, `GEE0`, `RHO0`) into the parameters of run case `i`, or of
//! every run case for `i = 0`. Without a mass file these are `MASINI`'s
//! defaults: mass 1, unit inertia, CG at the origin, `g` and `rho` 1.

use std::ops::RangeInclusive;

use super::names::RunNames;
use super::read::{RunGetReport, RunTables, case_headers, listed, parameters_given};
use super::tables::Parameter;
use crate::mass::MassFile;

/// The mass properties `MASPUT` copies (AVL's `RMASS0`, `RINER0`,
/// `XYZMASS0`, `UNITL`, `GEE0`, `RHO0`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MassValues {
    /// `RMASS0`: total mass.
    pub mass: f64,
    /// `RINER0`: the inertia tensor, moments on the diagonal and negated
    /// products off it.
    pub inertia: [[f64; 3]; 3],
    /// `XYZMASS0`: the CG, in the mass file's named length unit.
    pub cg: [f64; 3],
    /// `UNITL`: the `Lunit` value (the CG goes into the run case in `Lunit`).
    pub length_unit: f64,
    /// `GEE0`.
    pub gravity: f64,
    /// `RHO0`.
    pub density: f64,
}

impl Default for MassValues {
    /// `MASINI`'s values, used when there is no mass file.
    // Ported from AVL 3.52 amass.f: MASINI
    fn default() -> Self {
        Self {
            mass: 1.0,
            inertia: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
            cg: [0.0; 3],
            length_unit: 1.0,
            gravity: 1.0,
            density: 1.0,
        }
    }
}

impl MassValues {
    /// The values after `MASGET` read `file`, or `MASINI`'s without one.
    ///
    /// A file whose masses add up to zero gets what AVL computes from its
    /// division by zero: an infinite or NaN CG (the sign of `sum m x`) and
    /// NaN inertias.
    pub fn from_file(file: Option<&MassFile>) -> Self {
        let Some(f) = file else {
            return Self::default();
        };
        let unitl = f.length_unit.value;
        let (mass, inertia, cg) = match f.properties() {
            Some(p) => (p.mass, p.tensor(), p.cg),
            None => {
                // sum_m is zero: xcg = sum_mx / sum_m, and every inertia
                // has a term sum_m * (a CG product), which is 0 * inf or
                // 0 * NaN. The sums start at +0, as AVL's do (Rust's
                // `sum` starts at -0).
                let sum_m = f.items.iter().fold(0.0, |s, i| s + i.mass);
                let mut cg = [0.0; 3];
                for (k, c) in cg.iter_mut().enumerate() {
                    let sum_mx = f.items.iter().fold(0.0, |s, i| s + i.mass * i.xyz[k]);
                    *c = sum_mx / sum_m * unitl;
                }
                (sum_m * f.mass_unit.value, [[f64::NAN; 3]; 3], cg)
            }
        };
        Self {
            mass,
            inertia,
            cg,
            length_unit: unitl,
            gravity: f.gravity.value,
            density: f.density.value,
        }
    }
}

/// The run cases `MSET i` changes when `NRUN` cases exist: all of them for
/// `i = 0`, else case `i`; `None` when AVL refuses (`i` outside 1 to
/// `NRUN`, or no run case at all).
pub fn mset_cases(i: i64, nrun: usize) -> Option<RangeInclusive<usize>> {
    let (ir1, ir2) = if i == 0 { (1, nrun as i64) } else { (i, i) };
    (1..=nrun as i64)
        .contains(&ir1)
        .then_some(ir1 as usize..=ir2 as usize)
}

/// The parameters that [`put_mass`] sets.
pub const MSET_PARAMETERS: [Parameter; 12] = [
    Parameter::Mass,
    Parameter::Ixx,
    Parameter::Iyy,
    Parameter::Izz,
    Parameter::Ixy,
    Parameter::Iyz,
    Parameter::Izx,
    Parameter::Gravity,
    Parameter::Density,
    Parameter::XCg,
    Parameter::YCg,
    Parameter::ZCg,
];

/// Store the mass properties `m` in run cases `cases` (1-based).
// Ported from AVL 3.52 amass.f: MASPUT
pub fn put_mass(tables: &mut RunTables, cases: RangeInclusive<usize>, m: &MassValues) {
    for ir in cases {
        let p = &mut tables.parval[ir - 1];
        let mut set = |k: Parameter, v: f64| p[k as usize] = v;
        set(Parameter::Mass, m.mass);
        set(Parameter::Ixx, m.inertia[0][0]);
        set(Parameter::Iyy, m.inertia[1][1]);
        set(Parameter::Izz, m.inertia[2][2]);
        set(Parameter::Ixy, m.inertia[0][1]);
        set(Parameter::Iyz, m.inertia[1][2]);
        set(Parameter::Izx, m.inertia[2][0]);
        set(Parameter::Gravity, m.gravity);
        set(Parameter::Density, m.density);
        set(Parameter::XCg, m.cg[0] / m.length_unit);
        set(Parameter::YCg, m.cg[1] / m.length_unit);
        set(Parameter::ZCg, m.cg[2] / m.length_unit);
    }
}

/// T3935: a run case with a mass whose `Ixx`, `Iyy` and `Izz` no solid body
/// has, so that its modes are no airplane's.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OddInertia {
    /// The line of the run case's (first) header, from 1.
    pub line: usize,
    /// The run case, from 1.
    pub case: usize,
    /// `run case 1: ` and [`crate::mass::no_solid_body`]'s words.
    pub message: String,
}

impl OddInertia {
    /// The ones of a `.run` file, in the order of their headers; `report` and
    /// `tables` are [`super::read::read_run_bytes`]'s for the same bytes and
    /// names. A case without a line for one of the three, where AVL takes 0, is
    /// [`super::read::NotForModes`]' matter. None when AVL reads no case.
    pub fn all(
        bytes: &[u8],
        names: &RunNames,
        report: &RunGetReport,
        tables: &RunTables,
    ) -> Vec<Self> {
        if report.error.is_some() {
            return Vec::new();
        }
        let given = parameters_given(bytes, names, report, tables.nrun);
        let mut out: Vec<Self> = Vec::new();
        for (case, line) in case_headers(bytes, report.latin1) {
            let moments = [Parameter::Ixx, Parameter::Iyy, Parameter::Izz];
            let has = |p: &Parameter| given[case - 1][p.index() - 1];
            let values = &tables.parval[case - 1];
            if out.iter().any(|c| c.case == case)
                || !moments.iter().all(has)
                || values[Parameter::Mass as usize] <= 0.0
            {
                continue;
            }
            if let Some(doubt) = crate::mass::no_solid_body(moments.map(|p| values[p as usize])) {
                let message = format!("run case {case}: {doubt}");
                out.push(Self {
                    line,
                    case,
                    message,
                });
            }
        }
        out
    }
}

/// T3854: of `wanted` the parameters that `mass` really gives, with the values
/// `MSET` writes into a run case: the gravity and the density when a line sets
/// them, the mass, its inertias and `X_cg` to `Z_cg` when it has masses.
pub fn given_by(mass: &MassFile, wanted: &[Parameter]) -> Vec<(Parameter, f64)> {
    let mut of_file = RunTables::zeroed(0);
    put_mass(&mut of_file, 1..=1, &MassValues::from_file(Some(mass)));
    let masses = mass.properties().is_some();
    let gives = |p: Parameter| match p {
        Parameter::Gravity => mass.gives_gravity(),
        Parameter::Density => mass.gives_density(),
        Parameter::Mass
        | Parameter::Ixx
        | Parameter::Iyy
        | Parameter::Izz
        | Parameter::Ixy
        | Parameter::Iyz
        | Parameter::Izx
        | Parameter::XCg
        | Parameter::YCg
        | Parameter::ZCg => masses,
        _ => false,
    };
    (wanted.iter().copied())
        .filter(|p| gives(*p))
        .map(|p| (p, of_file.parval[0][p as usize]))
        .filter(|(_, v)| v.is_finite())
        .collect()
}

/// T3855: the first run case of a file none of whose cases has the masses of
/// the `.mass` file beside it, as after an edit of that file: AVL goes on with
/// the run case's until `MSET`, and says nothing.
#[derive(Debug, Clone, PartialEq)]
pub struct OtherMass {
    /// The line of the case's header.
    pub line: usize,
    /// The run case, from 1.
    pub case: usize,
    /// Of the mass, `Ixx`, `Iyy` and `Izz` those that differ: the run case's
    /// value and the mass file's.
    pub parameters: Vec<(Parameter, f64, f64)>,
}

impl OtherMass {
    /// By what part of the larger one two values must differ: far more than
    /// the six digits of a run file lose.
    pub const LEAST: f64 = 1e-3;

    /// The one of the `.run` file `bytes`, of which
    /// [`read_run_bytes`](super::read::read_run_bytes) with `names` gave
    /// `report` and `tables`. None when a case that gives any of the four has
    /// the mass file's values, and for a mass file without masses.
    pub fn of(
        bytes: &[u8],
        names: &RunNames,
        report: &RunGetReport,
        tables: &RunTables,
        mass: &MassFile,
    ) -> Option<Self> {
        mass.properties()?;
        if report.error.is_some() {
            return None;
        }
        let mut of_file = RunTables::zeroed(0);
        put_mass(&mut of_file, 1..=1, &MassValues::from_file(Some(mass)));
        let given = parameters_given(bytes, names, report, tables.nrun);
        let mut first = None;
        for (k, given) in given.iter().enumerate() {
            let four = [
                Parameter::Mass,
                Parameter::Ixx,
                Parameter::Iyy,
                Parameter::Izz,
            ];
            let four: Vec<_> = (four.into_iter())
                .filter(|p| given[p.index() - 1])
                .map(|p| {
                    (
                        p,
                        tables.parval[k][p as usize],
                        of_file.parval[0][p as usize],
                    )
                })
                .collect();
            if four.is_empty() {
                continue;
            }
            let differ = |&(_, a, b): &(Parameter, f64, f64)| {
                (a - b).abs() > Self::LEAST * a.abs().max(b.abs())
            };
            let parameters: Vec<_> = four.into_iter().filter(differ).collect();
            if parameters.is_empty() {
                return None;
            }
            first.get_or_insert((k + 1, parameters));
        }
        let (case, parameters) = first?;
        let headers = case_headers(bytes, report.latin1);
        let line = headers.iter().find(|(c, _)| *c == case)?.1;
        Some(Self {
            line,
            case,
            parameters,
        })
    }

    /// The note, without its line number; `mass` is the mass file's name:
    /// `run case 1 has mass 1.2 and Ixx 0.5, not supra.mass's 1.3 and 0.6;
    /// AVL 3.52 uses the run case's until `MSET 0``.
    pub fn message(&self, mass: &str) -> String {
        let six = |x: f64| crate::text::six_digits(x).to_string();
        let name = |p: Parameter| String::from_utf8_lossy(&p.name()).trim_end().to_string();
        let parts = self.parameters.iter();
        let run = parts
            .clone()
            .map(|&(p, a, _)| format!("{} {}", name(p), six(a)));
        format!(
            "run case {} has {}, not {mass}'s {}; AVL 3.52 uses the run case's until `MSET 0`",
            self.case,
            listed(run),
            listed(parts.map(|&(_, _, b)| six(b))),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mset_case_ranges() {
        assert_eq!(mset_cases(0, 3), Some(1..=3));
        assert_eq!(mset_cases(2, 3), Some(2..=2));
        assert_eq!(mset_cases(3, 3), Some(3..=3));
        assert_eq!(mset_cases(4, 3), None);
        assert_eq!(mset_cases(-1, 3), None);
        assert_eq!(mset_cases(0, 0), None);
        assert_eq!(mset_cases(1, 0), None);
    }

    #[test]
    fn defaults_are_masini() {
        let m = MassValues::from_file(None);
        assert_eq!(m, MassValues::default());
        let mut t = RunTables::zeroed(0);
        t.nrun = 2;
        t.parval[0] = [7.0; super::super::tables::IPTOT];
        put_mass(&mut t, 1..=1, &m);
        let p = t.parval[0];
        assert_eq!(p[Parameter::Mass as usize], 1.0);
        assert_eq!(p[Parameter::Ixx as usize], 1.0);
        assert_eq!(p[Parameter::Ixy as usize], 0.0);
        assert_eq!(p[Parameter::XCg as usize], 0.0);
        assert_eq!(p[Parameter::Alpha as usize], 7.0);
        assert_eq!(p[Parameter::Mach as usize], 7.0);
        assert_eq!(t.parval[1], [0.0; super::super::tables::IPTOT]);
    }
}
