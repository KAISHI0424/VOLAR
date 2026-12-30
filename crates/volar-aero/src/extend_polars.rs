//! Section polars carried on to 90 degrees (`volar stall --extend-polars`,
//! T3461; a sweep file's `extend_polars`, T3674): every set of a side file's
//! tables, and its flap tables, through `volar_io::polar::PolarSet::extended`
//! where it ends past stall. Not in AVL.

use volar_io::polar::PolarSet;
pub use volar_io::polar_extend::Extended;
use volar_io::polar_extend::NONE_PAST_STALL;

use crate::decamber::FlapTable;
use crate::polar::SpanPolars;
use crate::side_flaps::SideFlap;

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
