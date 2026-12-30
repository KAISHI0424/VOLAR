//! What `--extend-polars` (T3461) makes up of a state: the polars carried on
//! are `volar_aero::extend_polars`'.

use serde_json::{Value, json};
use volar_aero::decamber::{Decambered, StripSection};
pub use volar_aero::extend_polars::{Extended, extended};
use volar_aero::polar::SpanPolars;
use volar_aero::side_flaps::SideFlap;
use volar_geom::mesh::Mesh;
use volar_io::avl::AvlFile;

use crate::decambered::polars_of_strips;
use crate::modes_json::number;

/// `extended_polars` of the JSON.
#[must_use]
pub fn extended_json(e: &Extended) -> Value {
    json!({
        "above": e.above.map(number),
        "below": e.below.map(number),
        "left": e.left,
    })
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
