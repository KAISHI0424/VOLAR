//! `volar stall` (T2712): an alpha sweep with every strip decambered onto its
//! section polar (`volar_aero::decamber::stall_sweep`), the wing's largest
//! lift and where stall starts (`volar_aero::decamber::stall_onset`), as CSV,
//! as JSON and as lines for stderr. With its roll damping and the controls'
//! rolling moments at every angle on request (T3010), and the roll rate a
//! dropped wing settles at (T3382).

use std::fmt::Write as _;

use rayon::prelude::*;
use serde_json::{Value, json};
use volar_aero::autorotation::{AutorotationSearch, autorotation, roll_damping};
use volar_aero::camber::{camber_moment, control_moment};
use volar_aero::compress::{StripCritical, strip_critical_rows};
use volar_aero::decamber::{
    DecamberOptions, Decambered, StallOnset, StallSweep, StateVariable, StripCamber, StripSection,
    stall_margins, stall_onset, stall_sweep, state_derivative,
};
use volar_aero::polar::{SpanPolars, strip_weights};
use volar_aero::side_flaps::SideFlap;
use volar_aero::strip_sections::StripSections;
use volar_aero::{OperatingPoint, Prepared};
use volar_geom::mesh::Mesh;
use volar_io::avl::AvlFile;

use crate::decambered::{
    airplane_drag, airplane_lift, airplane_pitch, strip_drag, strip_induced_drag, strip_moment,
    strips,
};
use crate::modes_json::number;
use crate::strip_polars::strip_runs;

/// The onset angle is found to this many degrees.
pub const ONSET_TOLERANCE: f64 = 0.01;

/// The table's columns.
pub const HEADER: &str = "alpha,CL,CL_lattice,CDvis,Cm,stalled,on_branch,message";

/// The roll damping's column with `--damping` (T3010); one [`control_column`]
/// per control follows it.
pub const DAMPING: &str = "Clp";

/// The column of the rolling moment per degree of the control `name`.
#[must_use]
pub fn control_column(name: &str) -> String {
    format!("Cl_d({name})")
}

/// The columns with `--autorotation` (T3382), before the message: for the
/// right wing dropped and then the left, the steady `p'b/2V` and the one from
/// which the roll drives itself.
pub const AUTOROTATION: &str = "p'b/2V_right,from_right,p'b/2V_left,from_left";

/// What of the airplane's roll a table has at every angle.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct RollWanted {
    /// The roll damping and the controls' rolling moments (T3010).
    pub damping: bool,
    /// The steady roll rates a dropped wing settles at (T3382).
    pub autorotation: bool,
}

/// The rolling moment's derivatives at a decambered state (T3010), in AVL's
/// stability axes, as `volar derivs` prints them.
#[derive(Debug, Clone, PartialEq)]
pub struct RollDerivatives {
    /// `Clp`: per unit `p'b/2V`, the roll rate about the stability axis.
    pub clp: f64,
    /// `Cl_d`: per degree of each control of [`RollTable::controls`].
    pub controls: Vec<f64>,
}

/// The rolling moment's derivatives over a sweep.
#[derive(Debug, Clone)]
pub struct RollTable {
    /// The controls (from 0) with a column. One with a flap table has none:
    /// its strips' polars change with it, which the derivative leaves out.
    pub controls: Vec<usize>,
    /// Their names.
    pub names: Vec<String>,
    /// The controls left out, by name.
    pub without: Vec<String>,
    /// Each state's; `None` for a state that did not solve, or at a peak
    /// where the strips' equations have no slope.
    pub states: Vec<Option<RollDerivatives>>,
}

/// An alpha sweep past stall.
#[derive(Debug, Clone)]
pub struct StallTable {
    /// Each strip's section polar; `None` for one the side file covers with
    /// none.
    pub sections: Vec<Option<StripSection>>,
    /// The strips (from 0) whose Reynolds or Mach number lies outside a
    /// polar table, whose nearest set stands in.
    pub clamped: Vec<usize>,
    /// Whether the run case has no velocity (T3008): every Reynolds number is
    /// then 0, and every table's lowest set is read.
    pub no_velocity: bool,
    /// Every state and the first stalled one. Its own lift coefficients are
    /// referred to the area of all the strips: use [`Self::cl`] and
    /// [`Self::clmax`].
    pub sweep: StallSweep,
    /// The airplane's lift coefficient at each state, from the decambered
    /// strips on the file's `Sref` ([`airplane_lift`], T2999); `None` for a
    /// state that did not solve.
    pub cl: Vec<Option<f64>>,
    /// The largest of them and its angle (radians); `None` when no state
    /// solved.
    pub clmax: Option<(f64, f64)>,
    /// The lattice's own lift coefficient at each angle, as `cl`: the
    /// solve's `CLff`.
    pub lattice: Vec<f64>,
    /// Every strip's profile drag coefficient at each state (T2736): its
    /// polar's at the angle its section sees, or its `CDCL`'s at its lift
    /// where the side file has no polar for it; `None` for a strip with
    /// neither. Empty for a state that did not solve.
    pub strip_cd: Vec<Vec<Option<f64>>>,
    /// The airplane's profile drag coefficient at each state, from the
    /// strips' on the file's `Sref` ([`airplane_drag`]; a strip with neither
    /// polar nor `CDCL` adds none); `None` for a state that did not solve.
    pub cdvis: Vec<Option<f64>>,
    /// The airplane's pitching moment coefficient at each state about the
    /// state's reference point, from the strips' lift, drag and
    /// section moments ([`airplane_pitch`], T3060); `None` for a state that
    /// did not solve.
    pub cm: Vec<Option<f64>>,
    /// Where stall starts, `None` when no state is stalled; the message when
    /// no state between two of the sweep's solves.
    pub onset: Result<Option<StallOnset>, String>,
    /// The roll damping and the controls' rolling moments, when asked for.
    pub roll: Option<RollTable>,
    /// The steady roll at each state ([`autorotation`]) with the right wing
    /// dropped and with the left, when asked for (T3382); `None` for a state
    /// that did not solve.
    pub spins: Option<Vec<Option<[AutorotationSearch; 2]>>>,
}

/// The strips' rolling moment, now the library's (T3381).
pub use volar_aero::autorotation::stability_roll;

/// The rolling moment's derivatives at the decambered state `solution` of
/// `point`, with a value for each control (from 0) of `controls`; `None`
/// where the strips' equations have no slope.
#[must_use]
pub fn roll_derivatives(
    prep: &Prepared,
    (file, mesh): (&AvlFile, &Mesh),
    camber: &StripCamber,
    point: &OperatingPoint,
    sections: &[Option<StripSection>],
    solution: &Decambered,
    controls: &[usize],
) -> Option<RollDerivatives> {
    let along = |variable| {
        let d = state_derivative(prep, mesh, camber, point, sections, solution, variable).ok()?;
        let r = point.xyz_ref;
        Some(stability_roll((file, mesh), &d.cl, point.alpha, r))
    };
    let model = (file, mesh);
    let clp = roll_damping(prep, model, camber, point, sections, solution).ok()?;
    Some(RollDerivatives {
        clp,
        controls: controls
            .iter()
            .map(|&k| along(StateVariable::Control(k)))
            .collect::<Option<_>>()?,
    })
}

/// One side's search for `point.autorotation` in the JSON.
fn spin_json(s: &AutorotationSearch) -> Value {
    let found = s.found.as_ref();
    json!({
        "rate": found.map(|a| number(a.rate)),
        "from": s.driven_from.map(number),
        "moment": found.map(|a| number(a.moment)),
        "Clp": found.and_then(|a| a.damping).map(number),
        "to": number(s.to),
        "message": s.stopped.as_ref().map(ToString::to_string),
    })
}

/// A CSV cell, in quotes when it needs them.
pub(crate) fn csv_cell(text: &str) -> String {
    if text.contains(['"', ',', '\n']) {
        format!("\"{}\"", text.replace('"', "\"\""))
    } else {
        text.to_string()
    }
}

/// The sweep of `alphas` (radians, in the order given: up and back down
/// follows the stalled branch down) about the state `point`, the strips'
/// polars read at the Reynolds numbers `reynolds` and those of the flap
/// tables at the state's deflections. States that Newton's steps
/// from the last one don't reach come from
/// [`DecamberOptions::follow`]. The design variables are zero, or those
/// `prep` has built in ([`Prepared::twisted`]). `wanted` adds the rolling
/// moment's derivatives (T3010) and the steady roll rates (T3382) at every
/// state.
///
/// # Errors
/// The message of polars that give a strip no lift curve, of a deflection
/// outside its flap table, or of `wanted` for half an airplane (`iYsym`).
pub fn stall_table(
    prep: &Prepared,
    (file, mesh): (&AvlFile, &Mesh),
    polars: (&SpanPolars, &[SideFlap]),
    reynolds: &[f64],
    point: &OperatingPoint,
    alphas: &[f64],
    wanted: RollWanted,
) -> Result<StallTable, String> {
    let what = match wanted {
        RollWanted { damping: true, .. } => "the roll damping",
        _ => "autorotation",
    };
    if wanted != RollWanted::default() && file.header.iysym != 0 {
        return Err(format!(
            "{what} needs both halves of the airplane, and the file has one and its image \
             (iYsym {})",
            file.header.iysym
        ));
    }
    let at = (point.mach, &point.delcon[..]);
    let (sections, camber) = strips(prep, (file, mesh), polars, reynolds, at)?;
    let StripSections { sections, clamped } = sections;
    let opts = DecamberOptions {
        follow: true,
        ..DecamberOptions::default()
    };
    let sweep = stall_sweep(prep, mesh, &camber, point, alphas, &sections, opts);
    let tolerance = ONSET_TOLERANCE.to_radians();
    let onset = stall_onset(
        prep, mesh, &camber, point, &sections, opts, &sweep, tolerance,
    )
    .map_err(|e| e.to_string());
    let designs = vec![0.0; mesh.n_designs];
    let lattice = alphas
        .iter()
        .map(|&alpha| {
            let p = OperatingPoint {
                alpha,
                ..point.clone()
            };
            airplane_lift((file, mesh), &prep.strip_cl0(mesh, &p, &designs))
        })
        .collect();
    let weights = strip_weights(file).map_err(|e| format!("spanwise spacing: {e:?}"))?;
    let strip_cd: Vec<Vec<Option<f64>>> = sweep
        .points
        .iter()
        .map(|p| {
            let Ok(d) = &p.solution else {
                return Vec::new();
            };
            strip_drag(&sections, &weights, d)
        })
        .collect();
    let cdvis = strip_cd
        .iter()
        .map(|cd| (!cd.is_empty()).then(|| airplane_drag((file, mesh), cd)))
        .collect();
    // T3184: a polar is of its section as drawn, so a deflected control adds
    // the lattice's own moment, but for one whose flap table the strips read;
    // a strip without a polar keeps its camber's too.
    let beta = (1.0 - point.mach * point.mach).sqrt();
    let mut delcon = point.delcon.clone();
    for flap in polars.1 {
        delcon[flap.control] = 0.0;
    }
    let kept: Vec<f64> = (0..mesh.strips.len())
        .map(|j| {
            let camber = match &sections[j] {
                Some(_) => 0.0,
                None => camber_moment(mesh, j, beta),
            };
            camber + control_moment(mesh, j, beta, &delcon)
        })
        .collect();
    let cm = sweep
        .points
        .iter()
        .zip(&strip_cd)
        .map(|(p, cd)| {
            let d = p.solution.as_ref().ok()?;
            let induced = strip_induced_drag((file, mesh), &d.cl, point.mach);
            let drag = induced.iter().zip(cd).map(|(i, cd)| i + cd.unwrap_or(0.0));
            let drag: Vec<f64> = drag.collect();
            let own = strip_moment(&sections, d);
            let own: Vec<f64> = own.iter().zip(&kept).map(|(a, b)| a + b).collect();
            let of = (&d.cl[..], &drag[..], &own[..]);
            Some(airplane_pitch((file, mesh), of, p.alpha, point.xyz_ref))
        })
        .collect();
    let cl: Vec<Option<f64>> = sweep
        .points
        .iter()
        .map(|p| {
            let d = p.solution.as_ref().ok()?;
            Some(airplane_lift((file, mesh), &d.cl))
        })
        .collect();
    let mut clmax: Option<(f64, f64)> = None;
    for (p, cl) in sweep.points.iter().zip(&cl) {
        if let Some(cl) = *cl
            && clmax.is_none_or(|(most, _)| cl > most)
        {
            clmax = Some((cl, p.alpha));
        }
    }
    let roll = wanted.damping.then(|| {
        let names = file.control_names();
        let flapped = |k: &usize| polars.1.iter().any(|f| f.control == *k);
        let (without, controls): (Vec<usize>, Vec<usize>) =
            (0..mesh.n_controls).partition(|k| flapped(k));
        let named = |ks: &[usize]| ks.iter().map(|&k| names[k].to_string()).collect();
        let states = sweep.points.iter().map(|p| {
            let solution = p.solution.as_ref().ok()?;
            let at = OperatingPoint {
                alpha: p.alpha,
                ..point.clone()
            };
            let model = (file, mesh);
            roll_derivatives(prep, model, &camber, &at, &sections, solution, &controls)
        });
        RollTable {
            states: states.collect(),
            names: named(&controls),
            without: named(&without),
            controls,
        }
    });
    // Each search starts from its own state, so they run side by side.
    let spins = wanted.autorotation.then(|| {
        let states = sweep.points.par_iter().map(|p| {
            let solution = p.solution.as_ref().ok()?;
            let at = OperatingPoint {
                alpha: p.alpha,
                ..point.clone()
            };
            let model = (file, mesh);
            let to =
                |right| autorotation(prep, model, &camber, &at, &sections, solution, opts, right);
            Some(rayon::join(|| to(true), || to(false)).into())
        });
        states.collect()
    });
    Ok(StallTable {
        sections,
        clamped,
        no_velocity: !reynolds.is_empty() && reynolds.iter().all(|re| *re == 0.0),
        sweep,
        cl,
        clmax,
        lattice,
        strip_cd,
        cdvis,
        cm,
        onset,
        roll,
        spins,
    })
}

impl StallTable {
    /// The strips (from 1) past their polar's largest lift at state `k`;
    /// `None` for a state that did not solve.
    #[must_use]
    pub fn stalled(&self, k: usize) -> Option<Vec<usize>> {
        let solution = self.sweep.points[k].solution.as_ref().ok()?;
        let margins = stall_margins(&self.sections, solution);
        let past = |i: &usize| margins[*i].is_some_and(|m| m < 0.0);
        Some((0..margins.len()).filter(past).map(|i| i + 1).collect())
    }

    /// The angle where stall starts (radians) and the strip (from 0) it
    /// starts on, as [`Self::json`]'s `onset`: the sweep's own first stalled
    /// state where none nearer solves; `None` when no state is stalled.
    #[must_use]
    pub fn start(&self) -> Option<(f64, usize)> {
        match &self.onset {
            Ok(o) => o.as_ref().map(|o| (o.alpha, o.strip)),
            Err(_) => self.sweep.onset,
        }
    }

    /// How many states did not solve.
    #[must_use]
    pub fn failed(&self) -> usize {
        let points = &self.sweep.points;
        points.iter().filter(|p| p.solution.is_err()).count()
    }

    /// Every strip's critical Mach number at the largest lift (T2734), from
    /// its lift there, its thickness ratio `t_over_c` and the technology
    /// factor `kappa`; empty when no state solved.
    #[must_use]
    pub fn criticals_at_clmax(
        &self,
        mesh: &Mesh,
        t_over_c: &[f64],
        kappa: f64,
    ) -> Vec<StripCritical> {
        let top = |cl: &Option<f64>| *cl == self.clmax.map(|(cl, _)| cl);
        let k = self.cl.iter().position(top);
        let Some(Ok(d)) = k.map(|k| &self.sweep.points[k].solution) else {
            return Vec::new();
        };
        strip_critical_rows(mesh, &d.cl, t_over_c, kappa)
    }

    /// The table: a row per angle of `alphas` (degrees, as swept) with the
    /// airplane's lift coefficient `CL` from the decambered strips, the
    /// lattice's own, the strips' profile drag `CDvis` and pitching moment `Cm`, how many strips are
    /// stalled, whether the state continues the branch of the one before (`yes`, or `no` for the nearest solution
    /// found), and the message of a state that did not solve, whose other
    /// cells are empty but for the lattice's lift. The columns of
    /// [`Self::roll`] and then [`AUTOROTATION`] come before the message; a
    /// side whose rolls all die out has empty cells, and one whose steady
    /// roll was not found only the rate from which it is driven.
    #[must_use]
    pub fn csv(&self, alphas: &[f64]) -> String {
        let names = self.roll.iter().flat_map(|r| {
            let controls = r.names.iter().map(|n| csv_cell(&control_column(n)));
            std::iter::once(DAMPING.to_string()).chain(controls)
        });
        let names = names.chain(self.spins.iter().map(|_| AUTOROTATION.to_string()));
        let more: String = names.map(|n| format!("{n},")).collect();
        let (start, message) = HEADER.split_at(HEADER.len() - "message".len());
        let mut out = format!("{start}{more}{message}\n");
        for (k, (p, alpha)) in self.sweep.points.iter().zip(alphas).enumerate() {
            let lattice = self.lattice[k];
            let mut more: String =
                self.roll
                    .iter()
                    .fold(String::new(), |_, r| match &r.states[k] {
                        Some(d) => std::iter::once(&d.clp)
                            .chain(&d.controls)
                            .map(|x| format!("{x},"))
                            .collect(),
                        None => ",".repeat(1 + r.controls.len()),
                    });
            if let Some(spins) = &self.spins {
                for side in 0..2 {
                    let search = spins[k].as_ref().map(|s| &s[side]);
                    let rate = search.and_then(|s| s.found.as_ref()).map(|a| a.rate);
                    let from = search.and_then(|s| s.driven_from);
                    for x in [rate, from] {
                        more += &x.map_or_else(|| ",".to_string(), |x| format!("{x},"));
                    }
                }
            }
            let solved = self.cl[k].zip(self.cdvis[k]).zip(self.cm[k]);
            let _ = match (&p.solution, solved, self.stalled(k)) {
                (Ok(_), Some(((cl, cd), cm)), Some(stalled)) => {
                    let on = if p.on_branch { "yes" } else { "no" };
                    writeln!(
                        out,
                        "{alpha},{cl},{lattice},{cd},{cm},{},{on},{more}",
                        stalled.len()
                    )
                }
                (Err(e), ..) => {
                    let message = e.to_string().replace('"', "\"\"");
                    writeln!(out, "{alpha},,{lattice},,,,,{more}\"{message}\"")
                }
                _ => unreachable!("a solved state has a lift"),
            };
        }
        out
    }

    /// Strip `i`'s (from 0) name for a reader: its number, its surface and
    /// where it is.
    fn strip(&self, mesh: &Mesh, i: usize) -> String {
        let s = &mesh.strips[i];
        let surface = mesh.surfaces[s.surface].name.trim();
        format!("strip {} ({surface}, y {:.4})", i + 1, s.le.y)
    }

    /// The strips read outside a polar table, named, and why when the run
    /// case has no velocity, or `None`.
    #[must_use]
    pub fn clamp_note(&self) -> Option<String> {
        let strips: Vec<usize> = self.clamped.iter().map(|j| j + 1).collect();
        (!strips.is_empty()).then(|| {
            let why = if self.no_velocity {
                "; the run case's velocity is 0, so each table is read at its lowest \
                 Reynolds number"
            } else {
                ""
            };
            format!(
                "section polars read past their tables' edges (Reynolds or Mach number on {}){why}",
                strip_runs(&strips)
            )
        })
    }

    /// The controls without a column in [`Self::roll`], and why, or `None`.
    #[must_use]
    pub fn roll_note(&self) -> Option<String> {
        let without = &self.roll.as_ref()?.without;
        (!without.is_empty()).then(|| {
            format!(
                "no {} column: the side file has flap tables for {}, and the strips' polars \
                 change with the deflection",
                without
                    .iter()
                    .map(|n| control_column(n))
                    .collect::<Vec<_>>()
                    .join(" or "),
                without.join(" and ")
            )
        })
    }

    /// The angles (degrees, `alphas` as swept) where a roll still drives
    /// itself at the end of its search, and why the first one ends there, or
    /// `None`.
    #[must_use]
    pub fn spin_note(&self, alphas: &[f64]) -> Option<String> {
        let states = self.spins.as_ref()?.iter().zip(alphas);
        let mut driven = states.filter_map(|(s, alpha)| {
            let on = |s: &&AutorotationSearch| s.found.is_none() && s.driven_from.is_some();
            Some((alpha, s.as_ref()?.iter().find(on)?))
        });
        let (alpha, first) = driven.next()?;
        let more = match driven.count() {
            0 => String::new(),
            1 => " and at 1 more angle".to_string(),
            n => format!(" and at {n} more angles"),
        };
        let why = first.stopped.as_ref();
        let why = why.map_or_else(
            || "the largest rate looked at".to_string(),
            ToString::to_string,
        );
        Some(format!(
            "no steady roll found at alpha {alpha} deg{more}, where the roll still drives itself \
             at the search's end: past p'b/2V {:.2}, {why}",
            first.to
        ))
    }

    /// The state (from 0) of the least angle of the sweep from which on a
    /// dropped wing settles at a steady roll at every angle, to one side or the
    /// other (T3417). A state without such a rate, or without a solution, moves it
    /// past that state's angle; `None` when that leaves no angle, or the rolls
    /// were not asked for.
    #[must_use]
    pub fn rolls_from(&self) -> Option<usize> {
        let settles = |s: &Option<[AutorotationSearch; 2]>| {
            s.as_ref()
                .is_some_and(|sides| sides.iter().any(|side| side.found.is_some()))
        };
        let states = || self.spins.iter().flatten().zip(&self.sweep.points);
        let last = states()
            .filter(|(s, _)| !settles(s))
            .map(|(_, p)| p.alpha)
            .fold(f64::NEG_INFINITY, f64::max);
        states()
            .map(|(_, p)| p.alpha)
            .enumerate()
            .filter(|(_, a)| *a > last)
            .min_by(|(_, a), (_, b)| a.total_cmp(b))
            .map(|(k, _)| k)
    }

    /// The fastest steady roll of [`Self::spins`] and its angle, and
    /// [`Self::rolls_from`], a line for stderr, `None` when not asked for or
    /// no state solved.
    #[must_use]
    pub fn spin_summary(&self) -> Option<String> {
        let spins = self.spins.as_ref()?;
        self.clmax?;
        let mut fastest: Option<(f64, f64)> = None;
        let mut driven = false;
        for (s, p) in spins.iter().zip(&self.sweep.points) {
            for side in s.iter().flatten() {
                driven |= side.driven_from.is_some();
                let Some(a) = &side.found else { continue };
                let rate = a.rate.abs();
                if fastest.is_none_or(|(most, _)| rate > most) {
                    fastest = Some((rate, p.alpha));
                }
            }
        }
        Some(match fastest {
            Some((rate, alpha)) => {
                let from = self.rolls_from().map_or(String::new(), |k| {
                    format!(
                        ", and at every angle given from alpha {:.4} deg on",
                        self.sweep.points[k].alpha.to_degrees()
                    )
                });
                format!(
                    "a dropped wing keeps rolling at a p'b/2V of up to {rate:.4}, at alpha \
                     {:.4} deg{from}",
                    alpha.to_degrees()
                )
            }
            None if driven => {
                "a dropped wing drives its roll on, but no rate where it settles was found"
                    .to_string()
            }
            None => "a dropped wing's roll dies out at the angles given".to_string(),
        })
    }

    /// The largest lift and where stall starts, a line each, for stderr.
    #[must_use]
    pub fn summary(&self, mesh: &Mesh) -> Vec<String> {
        let mut out = Vec::new();
        out.push(match self.clmax {
            Some((cl, a)) => format!("largest CL {cl:.5} at alpha {:.4} deg", a.to_degrees()),
            None => "no state solved".to_string(),
        });
        out.push(match (&self.onset, self.sweep.onset) {
            (Ok(Some(o)), _) => {
                let (alpha, strip) = (o.alpha.to_degrees(), self.strip(mesh, o.strip));
                if o.below.is_some() {
                    format!("stall starts at alpha {alpha:.4} deg, on {strip}")
                } else {
                    format!(
                        "stalled from the first state on, alpha {alpha:.4} deg, most on {strip}"
                    )
                }
            }
            (Err(e), Some((a, i))) => format!(
                "stall starts below alpha {:.4} deg, on {}; no state nearer solves: {e}",
                a.to_degrees(),
                self.strip(mesh, i)
            ),
            _ if self.clmax.is_none() => return out,
            _ => "no strip stalls at the angles given".to_string(),
        });
        out
    }

    /// The table's parts of the JSON: `points`, `CLmax` and `onset`, and with
    /// the steady rolls `autorotation_from` ([`Self::rolls_from`]); angles in
    /// degrees, `alphas` as swept.
    #[must_use]
    pub fn json(&self, mesh: &Mesh, alphas: &[f64]) -> Value {
        let points: Vec<Value> = self
            .sweep
            .points
            .iter()
            .zip(alphas)
            .enumerate()
            .map(|(k, (p, alpha))| {
                let mut point = json!({
                    "alpha": number(*alpha),
                    "CL": self.cl[k].map(number),
                    "CL_lattice": number(self.lattice[k]),
                    "CDvis": self.cdvis[k].map(number),
                    "Cm": self.cm[k].map(number),
                    "stalled": self.stalled(k),
                    "on_branch": p.solution.is_ok().then_some(p.on_branch),
                    "warning": p.warning,
                    "message": p.solution.as_ref().err().map(ToString::to_string),
                });
                if let Some(r) = &self.roll {
                    let d = r.states[k].as_ref();
                    point["Clp"] = json!(d.map(|d| number(d.clp)));
                    let of = |i: usize| json!(d.map(|d| number(d.controls[i])));
                    let controls = r.names.iter().enumerate();
                    point["Cl_d"] = controls
                        .map(|(i, name)| (name.clone(), of(i)))
                        .collect::<serde_json::Map<_, _>>()
                        .into();
                }
                if let Some(spins) = &self.spins {
                    let sides = spins[k].as_ref();
                    point["autorotation"] = json!(sides.map(|[right, left]| {
                        json!({"right": spin_json(right), "left": spin_json(left)})
                    }));
                }
                point
            })
            .collect();
        let strip = |i: usize| {
            let s = &mesh.strips[i];
            json!({
                "strip": i + 1,
                "surface": mesh.surfaces[s.surface].name.trim(),
                "y": number(s.le.y),
            })
        };
        let onset = match (&self.onset, self.sweep.onset) {
            (Ok(Some(o)), _) => Some((o.alpha, o.below, o.strip, None)),
            (Err(e), Some((a, i))) => Some((a, None, i, Some(e))),
            _ => None,
        };
        let mut v = json!({
            "points": points,
            "CLmax": self.clmax.map(|(cl, a)| {
                json!({"CL": number(cl), "alpha": number(a.to_degrees())})
            }),
            "onset": onset.map(|(alpha, below, i, message)| {
                json!({
                    "alpha": number(alpha.to_degrees()),
                    "below": below.map(|b| number(b.to_degrees())),
                    "at": strip(i),
                    "message": message,
                })
            }),
        });
        if self.spins.is_some() {
            v["autorotation_from"] = json!(self.rolls_from().map(|k| number(alphas[k])));
        }
        v
    }
}
