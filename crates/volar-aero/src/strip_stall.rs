//! A wing's strips at one state on their own section polars, by decambering
//! (`volar solve --decamber`, T1592; a sweep's [`STALL_COLUMNS`], T3667): each
//! strip's lift curve at the state's Mach number and the strip's Reynolds
//! number ([`polars_of_strips`]), solved up to the state's angle of attack
//! ([`raised_to`]). Not in AVL.

use volar_geom::mesh::Mesh;
use volar_io::avl::AvlFile;
pub use volar_io::sweep::STALL_COLUMNS;

use crate::compress::karman_tsien_polar;
use crate::decamber::{
    DecamberOptions, Decambered, FlapTable, StallPoint, StripCamber, StripSection,
    flapped_sections, lattice_slope, stall_margins, stall_sweep_while,
};
use crate::polar::{SpanPolars, strip_weights};
use crate::side_flaps::SideFlap;
use crate::strip_sections::{StripSections, strip_sections};
use crate::{OperatingPoint, Prepared};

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
    let weights = strip_weights(file).map_err(|e| format!("spanwise spacing: {e}"))?;
    let slopes: Vec<f64> = (0..mesh.strips.len())
        .map(|j| lattice_slope(mesh, j))
        .collect();
    let mut sections =
        strip_sections(polars, &weights, reynolds, mach, &slopes).map_err(|e| e.to_string())?;
    for SideFlap { control, .. } in flaps {
        let table = flap_table((polars, flaps), *control, mach)?.expect("its own table");
        sections.sections = flapped_sections(mesh, &sections.sections, *control, &table, delcon)
            .map_err(|e| e.on_mesh(mesh))?;
    }
    Ok(sections)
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

/// Whole degrees in the order of [`approach`] in words, those that follow each
/// other as one: `0 to 3, 5`.
fn degree_runs(degrees: &[f64]) -> String {
    let mut runs: Vec<(i64, i64)> = Vec::new();
    for deg in degrees.iter().map(|a| a.round() as i64) {
        match runs.last_mut() {
            Some((_, to)) if (deg - *to).abs() == 1 => *to = deg,
            _ => runs.push((deg, deg)),
        }
    }
    let one = |(from, to): &(i64, i64)| match from == to {
        true => from.to_string(),
        false => format!("{from} to {to}"),
    };
    runs.iter().map(one).collect::<Vec<_>>().join(", ")
}

/// The solution at `point` of the strips on their `sections`, and past a
/// section's CLmax which branch it is ([`crate::decamber::branch_warning`]):
/// the one that comes from zero decambering at 0 deg, the angle of attack
/// raised a degree at a time ([`approach`]) with the rest of the state held.
/// A state on the way may have no solution where the one at `point` has
/// (T4024), as with a strip of the tail past its polar's end behind a lowered
/// flap: the next ones then go on from the last one that has, and the message
/// names those without (T4025).
///
/// # Errors
/// Where the state at `point` has no solution, the message of the first state
/// on the way without one, with both angles (T4028).
pub fn raised_to(
    prep: &Prepared,
    (mesh, camber): (&Mesh, &StripCamber),
    sections: &[Option<StripSection>],
    point: &OperatingPoint,
) -> Result<(Decambered, Option<String>), String> {
    let alphas = approach(point.alpha);
    // States Newton's steps don't reach from the last one, right at a peak or
    // inside a stall jump, come from paths through the polars (T2716).
    let opts = DecamberOptions {
        follow: true,
        ..DecamberOptions::default()
    };
    let last = |alphas: &[f64], go_on: fn(&StallPoint) -> bool| {
        let sweep = stall_sweep_while(prep, mesh, camber, point, alphas, sections, opts, go_on);
        let n = sweep.points.len();
        let none = sweep.points.iter().filter(|p| p.solution.is_err());
        let none: Vec<f64> = none.map(|p| p.alpha.to_degrees()).collect();
        let last = sweep.points.into_iter().next_back().expect("a state");
        // T4025: a stalled state says over which angles it was reached.
        let over = (!none.is_empty()).then(|| {
            format!(
                "; on the way from 0 there is no solution at {} deg, so another way may end on \
                 another branch",
                degree_runs(&none)
            )
        });
        let warning = last.warning.map(|w| w + &over.unwrap_or_default());
        let state = last.solution.map(|solution| (solution, warning));
        (n, state.map_err(|e| (last.alpha, e)))
    };
    // The first state without a solution ends the way: the search for one is
    // the slow part, and past a polar's end none of the next ones has any.
    let (n, state) = last(&alphas, |p| p.solution.is_ok());
    let (at, e) = match state {
        Ok(state) => return Ok(state),
        Err(e) => e,
    };
    if n < alphas.len() {
        // Only where the wanted state has one is the whole way worth it.
        let wanted = [&alphas[..n - 1], &alphas[alphas.len() - 1..]].concat();
        if let (_, Ok(state)) = last(&wanted, |_| true) {
            return Ok(last(&alphas, |_| true).1.unwrap_or(state));
        }
    }
    // T4028: a whole degree on the way is an angle that nobody asked for.
    let (at, wanted) = (at.to_degrees(), point.alpha.to_degrees());
    let at = match n < alphas.len() {
        true => {
            format!("no solution at alpha {wanted:.3} deg, nor at {at:.3} deg on the way from 0")
        }
        false => format!("at alpha {at:.3} deg"),
    };
    Err(format!("{at}: {}", e.on_mesh(mesh)))
}

/// The least of the strips' stall margins (degrees; `None` where no strip has
/// a section) with its strip (from 0), and how many strips stall: what
/// [`STALL_COLUMNS`] hold of a point, and `volar solve --decamber` of a case.
#[must_use]
pub fn least_margin(
    sections: &[Option<StripSection>],
    solution: &Decambered,
) -> (Option<(usize, f64)>, usize) {
    let margins = stall_margins(sections, solution);
    let of = |(i, m): (usize, &Option<f64>)| m.map(|m| (i, m));
    let margins: Vec<(usize, f64)> = margins.iter().enumerate().filter_map(of).collect();
    let stalled = margins.iter().filter(|(_, m)| *m < 0.0).count();
    let least = margins
        .into_iter()
        .reduce(|a, b| if b.1 < a.1 { b } else { a });
    (least, stalled)
}

#[cfg(test)]
mod tests {
    use super::{approach, degree_runs};

    /// T4025: up and down, one alone, two apart.
    #[test]
    fn degrees_in_words() {
        for (degrees, words) in [
            (&[0.0, 1.0, 2.0, 3.0, 5.0][..], "0 to 3, 5"),
            (&[0.0, -1.0, -3.0, -4.0], "0 to -1, -3 to -4"),
            (&[7.000_000_000_000_001], "7"),
            (&[2.0, 4.0, 6.0], "2, 4, 6"),
        ] {
            assert_eq!(degree_runs(degrees), words);
        }
    }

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
