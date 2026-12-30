//! Section polars carried on to 90 degrees (`volar stall --extend-polars`,
//! T3461; a sweep file's `extend_polars`, T3674): every set of a side file's
//! tables, and its flap tables, through `volar_io::polar::PolarSet::extended`
//! where it ends past stall. Not in AVL.

use volar_geom::mesh::Mesh;
use volar_io::avl::AvlFile;
use volar_io::polar::PolarSet;
pub use volar_io::polar_extend::Extended;
use volar_io::polar_extend::NONE_PAST_STALL;

use crate::decamber::{Decambered, FlapTable, StripSection};
use crate::polar::SpanPolars;
use crate::side_flaps::SideFlap;
use crate::strip_stall::polars_of_strips;

/// A flap table with all its polars carried on, or as it is when they don't
/// all go on the same way: their rows must stay at the same angles.
fn flap_table(table: &FlapTable, extended: &mut Extended) -> FlapTable {
    let deflections = table.deflections().to_vec();
    let own: Vec<PolarSet> = (deflections.iter())
        .map(|&d| table.polar_at(d).expect("its own deflection"))
        .collect();
    let Some(polars) = extended.take_table(&own) else {
        return table.clone();
    };
    FlapTable::new(deflections, polars).expect("the same rows in every polar")
}

/// The polars and flap tables of a side file, each carried on to 90 degrees
/// where it ends past stall, and what is made up in them.
///
/// # Errors
/// A message when no polar ends past stall and before 90 degrees.
pub fn extended(
    (span, flaps): (&SpanPolars, &[SideFlap]),
) -> Result<(SpanPolars, Vec<SideFlap>, Extended), String> {
    let mut found = Extended::default();
    let tables = (span.tables.iter())
        .map(|sets| sets.iter().map(|s| found.take(s)).collect())
        .collect();
    let flaps = (flaps.iter())
        .map(|f| SideFlap {
            control: f.control,
            table: flap_table(&f.table, &mut found),
        })
        .collect();
    if found.above.is_none() && found.below.is_none() {
        return Err(NONE_PAST_STALL.to_string());
    }
    let span = SpanPolars {
        tables,
        ..span.clone()
    };
    Ok((span, flaps, found))
}

/// The strips (from 1) of the state `d` whose section sees an angle outside
/// `own`, their polars' [`own_ends`]: their lift and drag are made up.
#[must_use]
pub fn made_up(
    sections: &[Option<StripSection>],
    own: &[Option<(f64, f64)>],
    d: &Decambered,
) -> Vec<usize> {
    let sections = sections.iter().zip(own).enumerate();
    let outside = sections.filter_map(|(i, (section, own))| {
        let (section, (first, last)) = (section.as_ref()?, (*own)?);
        let angle = section.sees(d.cl[i], d.delta[i]);
        (!(first..=last).contains(&angle.to_degrees())).then_some(i + 1)
    });
    outside.collect()
}

/// The first and the last angle (degrees) that each strip's polar was given
/// for (T3469), `polars` being those before [`extended`]; `None` for a strip
/// without one. The Reynolds numbers, the Mach number and the control values
/// are [`polars_of_strips`]'.
///
/// # Errors
/// Those of [`polars_of_strips`].
pub fn own_ends(
    model: (&AvlFile, &Mesh),
    polars: (&SpanPolars, &[SideFlap]),
    reynolds: &[f64],
    at: (f64, &[f64]),
) -> Result<Vec<Option<(f64, f64)>>, String> {
    let own = polars_of_strips(model, polars, reynolds, at)?;
    let ends = |alpha: &[f64]| (alpha[0], alpha[alpha.len() - 1]);
    Ok((own.sections.iter())
        .map(|s| s.as_ref().map(|s| ends(&s.polar.alpha)))
        .collect())
}
