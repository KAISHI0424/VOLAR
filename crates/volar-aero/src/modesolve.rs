//! MODE's `N` and `C` commands on OPER's solver: [`volar_dyn::modemenu::ModeSolver`]
//! for [`OperSolver`], so `mode_session` trims each run case as AVL does
//! (10 `EXEC` iterations from the session's state), builds `SYSMAT`'s or
//! `APPMAT`'s system at the state `EXEC` left and computes its eigenmodes.

use crate::exec::{Prepared, TrimError, case_constraints, references, store_converged};
use crate::modeanim::MODE_ITERATIONS;
use crate::modeinputs::sys_inputs;
use crate::operx::{OperSolver, exec_with_text, follow, solve_as_last, take_sections};
use volar_dyn::eigen::{Mode, eigenmodes_rg_order};
use volar_dyn::listing::sys_text;
use volar_dyn::modemenu::ModeSolver;
use volar_dyn::sysmat::{StateSpace, SysInputs, appmat, ip, refusal_text, sysmat};
use volar_io::run::read::RunTables;
use volar_io::run::tables::IVTOT;

/// The VOLAR line before a MODE listing whose system has the rate terms
/// (T1065).
pub const RATE_TERMS_NOTE: &str =
    " VOLAR: the system includes the alpha-dot and beta-dot terms (lagged wake)\n";

/// [`RATE_TERMS_NOTE`] when the terms' lags are along the freestream
/// (T1318).
pub const RATE_TERMS_ALONG_NOTE: &str = " VOLAR: the system includes the alpha-dot and beta-dot terms (lagged wake along the freestream)\n";

/// [`RATE_TERMS_NOTE`] when the terms' lags come from named surface
/// pairs (T1334).
pub const RATE_TERMS_PAIRS_NOTE: &str = " VOLAR: the system includes the alpha-dot and beta-dot terms (lagged wake of the named pairs)\n";

impl OperSolver {
    /// VOLAR's own (T1065): `system` with the alpha-dot and beta-dot terms
    /// at `point` ([`crate::lag::rate_terms`] with the setup the last
    /// `EXEC` used, or a new one when it no longer serves the state).
    fn with_rate_terms(
        &self,
        system: &volar_dyn::sysmat::StateSpace,
        inp: &volar_dyn::sysmat::SysInputs,
        point: &crate::exec::OperatingPoint,
    ) -> Result<volar_dyn::sysmat::StateSpace, String> {
        let fresh;
        let prep = match &self.last_setup {
            Some(a) if a.serves(point) => a.as_ref(),
            _ => {
                fresh = crate::exec::Prepared::new(
                    &self.case.avl,
                    &self.mesh,
                    point.mach,
                    point.xyz_ref,
                    point.xyz_ref,
                )
                .map_err(|e| format!("VOLAR: no rate terms: {e}"))?
                .with_force_options(self.session.force_options());
                &fresh
            }
        };
        let (file, mesh) = (&self.case.avl, &self.mesh);
        let terms = if !self.lag_pairs.is_empty() {
            let pairs = crate::operx::named_pairs(mesh, &self.lag_pairs)
                .map_err(|e| format!("VOLAR: no rate terms: {e}"))?;
            crate::lag::rate_terms_with(prep, file, mesh, point, &self.deldes, &pairs)
        } else if self.lag_along {
            crate::lag::rate_terms_along(prep, file, mesh, point, &self.deldes)
        } else {
            crate::lag::rate_terms(prep, file, mesh, point, &self.deldes)
        }
        .map_err(|e| format!("VOLAR: no rate terms: {e}"))?;
        volar_dyn::lagterms::with_rate_terms(system, inp, &terms)
            .map_err(|e| format!("VOLAR: no rate terms: {e}"))
    }

    /// With the options' `RT` on (T1065; T1294 for `S`), the note on `out`
    /// and [`OperSolver::with_rate_terms`]' system; else `system` as it is.
    fn listed_system(
        &self,
        system: StateSpace,
        inp: &SysInputs,
        point: &crate::exec::OperatingPoint,
        out: &mut String,
    ) -> Result<StateSpace, String> {
        if !self.rate_terms {
            return Ok(system);
        }
        out.push_str(if !self.lag_pairs.is_empty() {
            RATE_TERMS_PAIRS_NOTE
        } else if self.lag_along {
            RATE_TERMS_ALONG_NOTE
        } else {
            RATE_TERMS_NOTE
        });
        self.with_rate_terms(&system, inp, point)
    }
}

impl ModeSolver for OperSolver {
    fn n_variables(&self) -> usize {
        IVTOT + self.mesh.n_controls
    }

    // Ported from AVL 3.52 amode.f: MODE (commands N and C: EXEC, SYSMAT or APPMAT, EIGSOL)
    fn eigenmodes(
        &mut self,
        tables: &mut RunTables,
        ir: usize,
        approximate: bool,
        out: &mut String,
    ) -> Result<Vec<Mode>, String> {
        let (system, inp, point) = trimmed_system(self, tables, ir, approximate, out)?;
        // T3906: EISPACK's loop has no end on a NaN.
        let w = point.wrot;
        let flight = [point.alpha, point.beta, w.x, w.y, w.z];
        if flight.iter().chain(&point.delcon).any(|x| x.is_nan()) {
            return Err(format!(
                "the state of run case {ir} is NaN, which an earlier trim left: AVL's \
                 eigenvalue solver never ends on it (OPER's I command clears the state)"
            ));
        }
        let system = self.listed_system(system, &inp, &point, out)?;
        // T1018: in EISPACK RG's order, as AVL's N lists them.
        eigenmodes_rg_order(&system.a, inp.parval[ip::VEE], inp.bref, inp.unitl).map_err(|e| e.0)
    }

    // Ported from AVL 3.52 amode.f: MODE (commands S and SC: state from PARVAL, EXEC, SYSMAT or APPMAT, SYSSHO)
    fn system_text(
        &mut self,
        tables: &mut RunTables,
        ir: usize,
        approximate: bool,
        out: &mut String,
    ) -> Result<String, String> {
        let p = &tables.parval[ir - 1];
        let h = &self.case.avl.header;
        let dtr = std::f64::consts::PI / 180.0;
        self.session.set_flight_state(
            p[ip::ALFA] * dtr,
            p[ip::BETA] * dtr,
            [
                p[ip::ROTX] * 2.0 / h.bref,
                p[ip::ROTX + 1] * 2.0 / h.cref,
                p[ip::ROTX + 2] * 2.0 / h.bref,
            ],
        );
        let (system, inp, point) = trimmed_system(self, tables, ir, approximate, out)?;
        // T1294: VOLAR's own, as N lists its modes.
        let system = self.listed_system(system, &inp, &point, out)?;
        let controls = self.case.avl.control_name_bytes();
        Ok(sys_text(&system.a, &system.b, &controls))
    }
}

/// MODE's trim and system on run case `ir` (from 1): `EXEC` with MODE's
/// 10 iterations from the session's state, with the axes and the solver
/// options OPER's `O` menu was left with (its text to `out`, the
/// converged values stored in the run case), then `SYSMAT` or `APPMAT`
/// at the state `EXEC` left (also when it did not converge), keeping
/// `RSYS`.
fn trimmed_system(
    s: &mut OperSolver,
    tables: &mut RunTables,
    ir: usize,
    approximate: bool,
    out: &mut String,
) -> Result<(StateSpace, SysInputs, crate::exec::OperatingPoint), String> {
    follow(s, tables, None);
    s.last = None;
    let run = case_constraints(&s.case.run, &s.case.avl.header, s.mesh.n_controls, ir - 1)
        .map_err(|e| e.to_string())?;
    let mut text = Vec::new();
    take_sections(s, ir, &mut text);
    let r = exec_with_text(s, &run, MODE_ITERATIONS, s.axes, &mut text);
    out.push_str(&volar_io::text::bytes_text(&text));
    // MODE builds the system whether EXEC converged or not.
    let (point, solution) = match r {
        Ok(t) => {
            store_converged(
                &t,
                &references(&s.case.avl.header),
                &mut tables.parval[ir - 1],
            );
            follow(s, tables, None);
            (t.point, t.solution)
        }
        Err(e @ (TrimError::TooLarge { .. } | TrimError::NotConverged { .. })) => {
            let p = e.point().expect("a failed trim carries its state");
            let solution = Prepared::new(&s.case.avl, &s.mesh, p.mach, p.xyz_ref, p.xyz_ref)
                .map(|f| f.with_force_options(s.session.force_options()))
                .map_err(|e| format!("{e:?}"))
                .and_then(|f| solve_as_last(s, &f, p))?;
            (p.clone(), solution)
        }
        Err(e) => return Err(format!("{e}")),
    };
    let unitl = s.case.mass.as_ref().map(|m| m.length_unit.value);
    let mut inp = sys_inputs(
        &s.case.avl,
        &s.mesh,
        tables.parval[ir - 1],
        unitl,
        &solution,
    );
    // After a LOAD: AMASS and AINER as APPGET left them (T2786).
    if let Some(a) = &s.apparent {
        inp.amass = a.mass;
        inp.ainer = a.inertia;
    }
    let system = if approximate {
        appmat(&inp, s.rsys)
    } else {
        sysmat(&inp)
    }
    .map_err(|m| refusal_text(ir - 1, &m))?;
    s.rsys = system.r;
    Ok((system, inp, point))
}
