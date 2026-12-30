//! A solved state's stalled strips by decambering (`volar solve --polars
//! --decamber`, T1592): the section polars of a `--polars` side file as the
//! strips' lift curves (`volar_aero::strip_sections`), solved up to the
//! state's angle of attack (`volar_aero::decamber::stall_sweep`), as a
//! listing or as JSON (T2714).

use serde_json::{Value, json};
use volar_aero::compress::karman_tsien_polar;
use volar_aero::decamber::{
    DecamberOptions, Decambered, FlapTable, StallPoint, StripCamber, StripSection,
    flapped_sections, stall_alpha, stall_listing, stall_margins, stall_sweep_while,
};
use volar_aero::polar::{SpanPolars, StripWeight, strip_weights};
use volar_aero::side_flaps::SideFlap;
use volar_aero::strip_sections::{StripSections, strip_sections};
use volar_aero::{
    OperatingPoint, Prepared, StripCirculation, core_size, image_planes, trace_velocities,
    trefftz_trace,
};
use volar_geom::mesh::{Mesh, Strip};
use volar_io::avl::AvlFile;

use crate::modes_json::number;

/// A state with its strips decambered.
#[derive(Debug, Clone)]
pub struct DecamberedState {
    /// Each strip's section polar; `None` for one the side file covers with
    /// none.
    pub sections: Vec<Option<StripSection>>,
    /// The strips' lift and decambering.
    pub solution: Decambered,
    /// The airplane's lift coefficient from the strips' ([`airplane_lift`]).
    pub cl: f64,
    /// Every strip's profile drag coefficient ([`strip_drag`], T2997).
    pub cd: Vec<Option<f64>>,
    /// The airplane's from them ([`airplane_drag`]).
    pub cdvis: f64,
    /// Past a section's CLmax: which branch the solution follows
    /// (`volar_aero::decamber::branch_warning`).
    pub warning: Option<String>,
    /// The strips (from 1) whose polar is made up at the angle they see, for
    /// polars carried on to 90 deg (`--extend-polars`, T3655;
    /// [`Self::with_own_ends`]); `None` for polars as they are.
    pub made_up: Option<Vec<usize>>,
}

/// Every strip's profile drag coefficient at a decambered state (T2736): its
/// section polar's at the angle its section sees, so a stalled strip has the
/// drag of the far side of its lift peak, or its `CDCL`'s at its lift where
/// it has no polar; `None` for a strip with neither.
///
/// # Panics
/// If a strip's effective angle is outside its polar (a solved state's is
/// inside) or the slices don't hold one entry per strip.
#[must_use]
pub fn strip_drag(
    sections: &[Option<StripSection>],
    weights: &[StripWeight],
    solution: &Decambered,
) -> Vec<Option<f64>> {
    let strip = |(i, s): (usize, &Option<StripSection>)| match s {
        Some(s) => {
            let sees = s.sees(solution.cl[i], solution.delta[i]);
            let at = s.polar.at_alpha(sees.to_degrees());
            Some(at.expect("a solved strip is inside its polar").cd)
        }
        None => weights[i].cdcl_drag(solution.cl[i]).map(|(cd, _)| cd),
    };
    sections.iter().enumerate().map(strip).collect()
}

/// The strips' coefficients `c` summed over their areas `area` and referred
/// to the file's `Sref`, a half model (`iYsym` 1) counted twice as AVL does.
fn over_sref(
    (file, mesh): (&AvlFile, &Mesh),
    c: impl Iterator<Item = f64>,
    area: impl Fn(&Strip) -> f64,
) -> f64 {
    let sum: f64 = c.zip(&mesh.strips).map(|(c, s)| c * area(s)).sum();
    let image = if file.header.iysym == 1 { 2.0 } else { 1.0 };
    image * sum / file.header.sref_used()
}

/// The airplane's lift coefficient from its strips' `cl` (T2999), each over
/// its strip's area seen from above, on the file's `Sref`: of the lattice's
/// own strips it is the solve's `CLff`, AVL's lift in the Trefftz plane.
#[must_use]
pub fn airplane_lift(at: (&AvlFile, &Mesh), cl: &[f64]) -> f64 {
    let above = |s: &Strip| s.chord * s.width * s.trefftz_normal_z;
    over_sref(at, cl.iter().copied(), above)
}

/// The airplane's profile drag coefficient from its strips' `cd` on the
/// file's `Sref`; a strip without a drag adds none.
#[must_use]
pub fn airplane_drag(at: (&AvlFile, &Mesh), cd: &[Option<f64>]) -> f64 {
    let cd = cd.iter().map(|c| c.unwrap_or(0.0));
    over_sref(at, cd, |s| s.chord * s.width)
}

/// Every strip's section moment coefficient about its quarter chord at a
/// decambered state (T3060), nose up: its polar's at the angle its section
/// sees; 0 for a strip without one.
///
/// # Panics
/// As [`strip_drag`].
#[must_use]
pub fn strip_moment(sections: &[Option<StripSection>], solution: &Decambered) -> Vec<f64> {
    let strip = |(i, s): (usize, &Option<StripSection>)| {
        let Some(s) = s else {
            return 0.0;
        };
        let sees = s.sees(solution.cl[i], solution.delta[i]);
        let at = s.polar.at_alpha(sees.to_degrees());
        at.expect("a solved strip is inside its polar").cm
    };
    sections.iter().enumerate().map(strip).collect()
}

/// Every strip's induced drag coefficient from its and the others' lift `cl`
/// at the Mach number `mach` (T3060): the lift turned back by half the
/// downwash far behind, as AVL's Trefftz plane has it, so that their sum over
/// the strips' areas is the solve's `CDff`.
#[must_use]
pub fn strip_induced_drag((file, mesh): (&AvlFile, &Mesh), cl: &[f64], mach: f64) -> Vec<f64> {
    let strengths: Vec<StripCirculation> = cl
        .iter()
        .zip(&mesh.strips)
        .map(|(cl, s)| StripCirculation {
            gams: 0.5 * cl * s.chord,
            gams_u: Default::default(),
            gams_d: Vec::new(),
            gams_g: Vec::new(),
        })
        .collect();
    let (planes, core) = (image_planes(&file.header), core_size(&file.header));
    let trace = trefftz_trace(mesh, mach);
    trace_velocities(mesh, &trace, &strengths, planes, core)
        .iter()
        .zip(cl)
        .map(|(v, cl)| 0.5 * cl * v.dwwake)
        .collect()
}

/// The airplane's pitching moment coefficient (nose up, on the file's `Sref`
/// and `Cref`) about `reference` at the angle of attack `alpha` (radians),
/// from its strips' `cl`, `cd` (profile and induced) and `cm` (T3060): each
/// strip's lift, at a right angle to the freestream along its normal in the
/// Trefftz plane, and its drag along the freestream act at its quarter chord,
/// and `cm` turns the section about its span. The sideslip and the bodies are
/// left out.
#[must_use]
pub fn airplane_pitch(
    (file, mesh): (&AvlFile, &Mesh),
    (cl, cd, cm): (&[f64], &[f64], &[f64]),
    alpha: f64,
    reference: [f64; 3],
) -> f64 {
    let wind = volar_aero::vinfab(alpha, 0.0).v;
    let of = |i: usize| {
        let s = &mesh.strips[i];
        let (x, z) = (
            s.le.x + 0.25 * s.chord - reference[0],
            s.le.z - reference[2],
        );
        let (up, drag) = (cl[i] * s.trefftz_normal_z, cd[i]);
        let (aft, above) = (drag * wind.x - up * wind.z, drag * wind.z + up * wind.x);
        z * aft - x * above + cm[i] * s.chord * s.trefftz_normal_z
    };
    let moments = (0..mesh.strips.len()).map(of);
    over_sref((file, mesh), moments, |s| s.chord * s.width) / file.header.cref_used()
}

/// The angles of attack (radians) on the way to `alpha`: 0, then every whole
/// degree towards it, then `alpha` itself.
#[must_use]
pub fn approach(alpha: f64) -> Vec<f64> {
    let mut out = vec![0.0];
    for degree in 1..=90_i32 {
        let step = (f64::from(degree) * alpha.signum()).to_radians();
        if step.abs() >= alpha.abs() - 1e-9 {
            break;
        }
        out.push(step);
    }
    if alpha != 0.0 {
        out.push(alpha);
    }
    out
}

/// Each strip's section polar at the Mach number `mach` and the Reynolds
/// number `reynolds[j]`, and which strips are outside a table. The strips a
/// control of `flaps` moves get its table's polar at their deflection, from
/// the control values `delcon` (degrees; T2727).
///
/// # Errors
/// The message of polars that give a strip no lift curve, or of a deflection
/// outside its flap table.
pub fn polars_of_strips(
    (file, mesh): (&AvlFile, &Mesh),
    (polars, flaps): (&SpanPolars, &[SideFlap]),
    reynolds: &[f64],
    (mach, delcon): (f64, &[f64]),
) -> Result<StripSections, String> {
    let weights = strip_weights(file).map_err(|e| format!("spanwise spacing: {e:?}"))?;
    let mut sections =
        strip_sections(polars, &weights, reynolds, mach).map_err(|e| e.to_string())?;
    for SideFlap { control, .. } in flaps {
        let table = flap_table((polars, flaps), *control, mach)?.expect("its own table");
        sections.sections = flapped_sections(mesh, &sections.sections, *control, &table, delcon)
            .map_err(|e| e.to_string())?;
    }
    Ok(sections)
}

/// What decambering a state needs: [`polars_of_strips`] and the strips' camber
/// solutions.
///
/// # Errors
/// Those of [`polars_of_strips`].
pub fn strips(
    prep: &Prepared,
    model: (&AvlFile, &Mesh),
    polars: (&SpanPolars, &[SideFlap]),
    reynolds: &[f64],
    at: (f64, &[f64]),
) -> Result<(StripSections, StripCamber), String> {
    let sections = polars_of_strips(model, polars, reynolds, at)?;
    let camber = prep.strip_camber(model.1).map_err(|e| e.to_string())?;
    Ok((sections, camber))
}

/// The flap table of control `control` (from 0) at the Mach number `mach`;
/// `None` for a control without one.
///
/// # Errors
/// The message of a table that the Karman-Tsien rule can't take there.
pub fn flap_table(
    (polars, flaps): (&SpanPolars, &[SideFlap]),
    control: usize,
    mach: f64,
) -> Result<Option<FlapTable>, String> {
    let of = flaps.iter().find(|flap| flap.control == control);
    of.map(|flap| match polars.karman_tsien {
        true => at_mach(&flap.table, mach),
        false => Ok(flap.table.clone()),
    })
    .transpose()
}

/// A flap table measured at Mach 0 at Mach `mach` by the Karman-Tsien rule
/// (T2711), as `strip_sections` takes the sections' own.
fn at_mach(table: &FlapTable, mach: f64) -> Result<FlapTable, String> {
    let deflections = table.deflections().to_vec();
    let polars: Option<Vec<_>> = deflections
        .iter()
        .map(|&d| karman_tsien_polar(&table.polar_at(d)?, mach))
        .collect();
    let polars = polars.ok_or(
        "a flap table's lift or moment is too negative for the Karman-Tsien rule at its Mach number",
    )?;
    FlapTable::new(deflections, polars).map_err(|e| e.to_string())
}

/// `point` with every strip decambered onto its section polar at the
/// Reynolds number `reynolds[j]`: the branch that comes from zero
/// decambering at 0 deg, the angle of attack raised a degree at a time
/// ([`approach`]) with the rest of the state held. The design variables are
/// zero, or those `prep` has built in ([`Prepared::twisted`]).
///
/// # Errors
/// A message: polars that give a strip no lift curve, or a state on the way
/// that does not solve (an effective angle outside its polar, no
/// convergence).
pub fn decambered_state(
    prep: &Prepared,
    (file, mesh): (&AvlFile, &Mesh),
    polars: (&SpanPolars, &[SideFlap]),
    reynolds: &[f64],
    point: &OperatingPoint,
) -> Result<DecamberedState, String> {
    let at = (point.mach, &point.delcon[..]);
    let (sections, camber) = strips(prep, (file, mesh), polars, reynolds, at)?;
    on_sections(prep, (file, mesh), (sections.sections, &camber), point)
}

/// [`decambered_state`] with the normals turned by the whole angles of the
/// controls and of the design changes `deldes` (degrees), where that takes
/// each as AVL's straight-line change (T3627). The strips' polars are the
/// same, a flap table's at the deflection of `point` too, and so is the way
/// from 0 deg; only the lattice's lift differs, still linear in the
/// decambering. It costs a setup. Without deflections it is
/// [`decambered_state`]'s bit for bit.
///
/// # Errors
/// Those of [`decambered_state`], and a setup's.
pub fn decambered_whole_angles(
    (file, mesh): (&AvlFile, &Mesh),
    polars: (&SpanPolars, &[SideFlap]),
    reynolds: &[f64],
    point: &OperatingPoint,
    deldes: &[f64],
) -> Result<DecamberedState, String> {
    let at = (point.mach, &point.delcon[..]);
    let sections = polars_of_strips((file, mesh), polars, reynolds, at)?.sections;
    let mut turned = mesh.clone();
    turned.set_deflections(deldes, &point.delcon);
    // The mesh holds the deflections now.
    let mut point = point.clone();
    point.delcon.fill(0.0);
    let prep = Prepared::new(file, &turned, point.mach, point.xyz_ref, point.xyz_ref)
        .map_err(|e| e.to_string())?;
    let camber = prep.strip_camber(&turned).map_err(|e| e.to_string())?;
    on_sections(&prep, (file, &turned), (sections, &camber), &point)
}

/// [`decambered_state`] with the strips' polars and camber solutions at hand.
fn on_sections(
    prep: &Prepared,
    (file, mesh): (&AvlFile, &Mesh),
    (sections, camber): (Vec<Option<StripSection>>, &StripCamber),
    point: &OperatingPoint,
) -> Result<DecamberedState, String> {
    let alphas = approach(point.alpha);
    // States Newton's steps don't reach from the last one, right at a peak or
    // inside a stall jump, come from paths through the polars (T2716).
    let opts = DecamberOptions {
        follow: true,
        ..DecamberOptions::default()
    };
    // The first state without a solution is the error: no need to look for
    // the ones after it.
    let solved = |p: &StallPoint| p.solution.is_ok();
    let sweep = stall_sweep_while(prep, mesh, camber, point, &alphas, &sections, opts, solved);
    let last = sweep.points.into_iter().next_back().expect("a state");
    if let Err(e) = &last.solution {
        return Err(format!("at alpha {:.3} deg: {e}", last.alpha.to_degrees()));
    }
    let solution = last.solution.expect("solved above");
    let weights = strip_weights(file).map_err(|e| format!("spanwise spacing: {e:?}"))?;
    let cd = strip_drag(&sections, &weights, &solution);
    Ok(DecamberedState {
        sections,
        cl: airplane_lift((file, mesh), &solution.cl),
        cdvis: airplane_drag((file, mesh), &cd),
        cd,
        solution,
        warning: last.warning,
        made_up: None,
    })
}

/// Strip `i`'s (from 0) name for a reader: its number, its surface and where
/// it is.
#[must_use]
pub fn strip_name(mesh: &Mesh, i: usize) -> String {
    let s = &mesh.strips[i];
    let surface = mesh.surfaces[s.surface].name.trim();
    format!("strip {} ({surface}, y {:.4})", i + 1, s.le.y)
}

/// The block after the last of several run cases (T3660): `rows`, one of
/// [`DecamberedState::summary`] per case, below a line of dashes.
#[must_use]
pub fn summary_block(rows: &[String]) -> String {
    let head = format!(
        " {}\n VOLAR decambering: {} run cases",
        "-".repeat(63),
        rows.len()
    );
    let columns = "   case     alpha  stalled    margin  least margin at";
    format!("{head}\n{columns}\n{}", rows.concat())
}

impl DecamberedState {
    /// Run case `case` in one line of [`summary_block`], at angle of attack
    /// `alpha` (radians): how many strips stall, and the least margin
    /// (degrees) with the first strip that has it.
    #[must_use]
    pub fn summary(&self, mesh: &Mesh, case: usize, alpha: f64) -> String {
        let margins = stall_margins(&self.sections, &self.solution);
        let of = |(i, m): (usize, &Option<f64>)| m.map(|m| (i, m));
        let margins: Vec<(usize, f64)> = margins.iter().enumerate().filter_map(of).collect();
        let stalled = margins.iter().filter(|(_, m)| *m < 0.0).count();
        let least = margins
            .into_iter()
            .reduce(|a, b| if b.1 < a.1 { b } else { a });
        let least = least.map_or_else(
            || "        -  no strip has a polar".to_string(),
            |(i, m)| format!("{m:9.4}  {}", strip_name(mesh, i)),
        );
        format!(" {case:6} {:9.4} {stalled:8} {least}\n", alpha.to_degrees())
    }

    /// The state of polars carried on to 90 deg, which [`Self::listing`] and
    /// [`Self::json`] then say of its strips; `own` are the ends of the
    /// strips' own polars (`crate::extend_polars::own_ends`).
    #[must_use]
    pub fn with_own_ends(mut self, own: &[Option<(f64, f64)>]) -> Self {
        self.made_up = Some(crate::extend_polars::made_up(
            &self.sections,
            own,
            &self.solution,
        ));
        self
    }

    /// The listing's block for the state at angle of attack `alpha`
    /// (radians): `volar_aero::decamber::stall_listing`, then a line with
    /// the airplane's lift and profile drag from the strips (T2997), and
    /// with polars carried on one that counts the strips past their own (T3655).
    #[must_use]
    pub fn listing(&self, mesh: &Mesh, alpha: f64) -> String {
        let block = stall_listing(mesh, &self.sections, &self.solution, alpha);
        let (cl, cd) = (self.cl, self.cdvis);
        let made_up = self.made_up.as_ref().map_or_else(String::new, |up| {
            let (n, of) = (up.len(), self.sections.len());
            format!(" VOLAR: {n} of {of} strips on made-up polars\n")
        });
        format!("{block} VOLAR: CL {cl:.5}, CDvis {cd:.5} from the strips\n{made_up}")
    }

    /// The state as a case's `decambered` object (T2714): the airplane's lift
    /// `CL` and profile drag `CDvis`, the `stalled` strips (from 1), the
    /// `warning` past stall, and each strip's `cl`, `cd`, its `decambering`, and by its section polar the
    /// effective angle `alpha_eff`, the stall angle `alpha_stall` and the
    /// `margin` left, all in degrees; null for a strip without a polar. With
    /// polars carried on also the strips on the `made_up` part (T3655).
    #[must_use]
    pub fn json(&self) -> Value {
        let margins = stall_margins(&self.sections, &self.solution);
        let (cl, delta) = (&self.solution.cl, &self.solution.delta);
        let strips: Vec<Value> = self
            .sections
            .iter()
            .enumerate()
            .map(|(i, s)| {
                let given = |v: Option<f64>| v.map_or(Value::Null, number);
                json!({
                    "strip": i + 1,
                    "cl": number(cl[i]),
                    "cd": given(self.cd[i]),
                    "decambering": given(s.as_ref().map(|_| delta[i].to_degrees())),
                    "alpha_eff": given(s.as_ref().map(|s| {
                        s.sees(cl[i], delta[i]).to_degrees()
                    })),
                    "alpha_stall": given(s.as_ref().map(|s| stall_alpha(&s.polar))),
                    "margin": given(margins[i]),
                })
            })
            .collect();
        let stalled: Vec<usize> = (0..margins.len())
            .filter(|&i| margins[i].is_some_and(|m| m < 0.0))
            .map(|i| i + 1)
            .collect();
        let mut v = json!({
            "CL": number(self.cl),
            "CDvis": number(self.cdvis),
            "stalled": stalled,
            "warning": self.warning,
            "strips": strips,
        });
        if let Some(made_up) = &self.made_up {
            v["made_up"] = json!(made_up);
        }
        v
    }
}

#[cfg(test)]
mod tests {
    use super::approach;

    /// 0, whole degrees strictly between, the angle itself bit for bit.
    #[test]
    fn the_way_to_an_angle() {
        let degrees = |a: f64| -> Vec<f64> {
            let way = approach(a.to_radians());
            assert_eq!(way.last(), Some(&a.to_radians()));
            way.iter()
                .map(|x| (x.to_degrees() * 1e9).round() / 1e9)
                .collect()
        };
        assert_eq!(degrees(0.0), [0.0]);
        assert_eq!(degrees(0.4), [0.0, 0.4]);
        assert_eq!(degrees(1.0), [0.0, 1.0]);
        assert_eq!(degrees(3.25), [0.0, 1.0, 2.0, 3.0, 3.25]);
        assert_eq!(degrees(3.0), [0.0, 1.0, 2.0, 3.0]);
        assert_eq!(degrees(-2.5), [0.0, -1.0, -2.0, -2.5]);
        assert_eq!(approach(7f64.to_radians()).len(), 8);
    }
}
