//! `volar trim --trim-convergence` (T3212, VOLAR's own): how far a trim's own
//! answers, the angles, rates and deflections that its targets move, are from
//! those on an endlessly fine mesh. The case is trimmed to the same targets on
//! the mesh with twice the vortices, where `--convergence` solves the trimmed
//! state there and doesn't trim it again.

use serde_json::{Value, json};
use volar_aero::TotalForceValues;
use volar_aero::convergence::Estimate;
use volar_io::run::tables::{ICTOT, IVTOT};

use crate::solve_json::estimate_json;

/// A trim on the file's mesh and on the one with twice the vortices.
#[derive(Debug, Clone, PartialEq)]
pub struct TrimConvergence {
    /// What the targets move, by its name: angles and deflections in degrees,
    /// rates as AVL's `p'b/2V`, `qc/2V` and `r'b/2V`.
    pub moved: Vec<(String, Estimate)>,
    /// `CLtot` of each trim.
    pub cl: Estimate,
    /// `CDind` of each trim.
    pub cdi: Estimate,
}

impl TrimConvergence {
    /// From the constraint of each variable (`ICON`, from 1), the controls'
    /// names, and the listed values and deflections of the trim on the file's
    /// mesh and on the finer one. A variable whose constraint is its own value
    /// moves on neither.
    #[must_use]
    pub fn new(
        icon: &[usize],
        controls: &[&str],
        (mesh, deflections): (&TotalForceValues, &[f64]),
        (twice, finer): (&TotalForceValues, &[f64]),
    ) -> Self {
        let flight = [
            ("alpha", mesh.alpha, twice.alpha),
            ("beta", mesh.beta, twice.beta),
            ("p'b/2V", mesh.pb2v_s, twice.pb2v_s),
            ("qc/2V", mesh.qc2v, twice.qc2v),
            ("r'b/2V", mesh.rb2v_s, twice.rb2v_s),
        ];
        let turned = deflections.iter().zip(finer);
        let turned = controls.iter().zip(turned).map(|(n, (a, b))| (*n, *a, *b));
        let own = |v: usize| if v < IVTOT { v } else { v - IVTOT + ICTOT };
        let moved = (flight.into_iter().chain(turned).enumerate())
            .filter(|(v, _)| icon[*v] != own(*v) + 1)
            .map(|(_, (name, a, b))| (name.to_string(), Estimate::new(a, b)))
            .collect();
        Self {
            moved,
            cl: Estimate::new(mesh.cl, twice.cl),
            cdi: Estimate::new(mesh.cdi, twice.cdi),
        }
    }

    /// The block after run case `case`'s listing, a line of dashes above it.
    #[must_use]
    pub fn text(&self, case: usize) -> String {
        let totals = [("CLtot", self.cl), ("CDind", self.cdi)];
        let moved = self.moved.iter().map(|(n, e)| (&**n, *e));
        let rows: Vec<(&str, Estimate)> = moved.chain(totals).collect();
        let width = rows.iter().map(|r| r.0.chars().count()).max().unwrap_or(0);
        let mut out = format!(
            " {}\n Trim of run case {case} on finer meshes (Richardson, first order; VOLAR's own)\n\n",
            "-".repeat(63)
        );
        out += &format!(
            "  {:width$}     this mesh   twice the counts   extrapolated    this mesh is off by\n",
            ""
        );
        // Rounding leaves a control that isn't needed at -0.0000000.
        let zero = |v: f64| if v.abs() < 5e-8 { 0.0 } else { v };
        for (name, e) in rows {
            out += &format!(
                "  {name:<width$} {:>13.7} {:>18.7} {:>14.7} {:>22.7}\n",
                zero(e.coarse),
                zero(e.fine),
                zero(e.extrapolated),
                zero(e.coarse_error()),
            );
        }
        if self.moved.is_empty() {
            out += "\n  No target moves an angle, a rate or a control of this case.\n";
        }
        out
    }

    /// The object `trim_convergence` of `--json`.
    #[must_use]
    pub fn json(&self) -> Value {
        let moved = self.moved.iter().map(|(name, e)| {
            let mut of = estimate_json(*e);
            of["name"] = json!(name);
            of
        });
        json!({
            "moved": moved.collect::<Vec<_>>(),
            "CL": estimate_json(self.cl),
            "CDind": estimate_json(self.cdi),
        })
    }
}
