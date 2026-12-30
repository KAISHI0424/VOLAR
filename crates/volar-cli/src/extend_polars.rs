//! Section polars carried on to 90 degrees for `volar stall --extend-polars`
//! (T3461): every set of a side file's tables, and its flap tables, through
//! `volar_io::polar::PolarSet::extended` where it ends past stall.

use serde_json::{Value, json};
use volar_aero::decamber::{Decambered, FlapTable, StripSection};
use volar_aero::polar::SpanPolars;
use volar_aero::side_flaps::SideFlap;
use volar_geom::mesh::Mesh;
use volar_io::avl::AvlFile;
use volar_io::polar::PolarSet;
use volar_io::polar_extend::PLATE_CD;

use crate::decambered::polars_of_strips;
use crate::modes_json::number;

/// Which parts of the polars are made up.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Extended {
    /// The lowest angle (degrees) above which a polar is made up; `None` when
    /// none was carried on upwards.
    pub above: Option<f64>,
    /// The highest angle below which one is, downwards.
    pub below: Option<f64>,
    /// The polars that end before their section stalls, either way, and stay
    /// as they are.
    pub left: usize,
    /// All of them.
    pub count: usize,
}

impl Extended {
    /// Counts `set`, and gives it carried on where it ends past stall.
    fn take(&mut self, set: &PolarSet) -> PolarSet {
        self.count += 1;
        let Ok(e) = set.extended(PLATE_CD) else {
            self.left += 1;
            return set.clone();
        };
        self.carried((e.below, e.above), set);
        e.set
    }

    /// `set` was carried on by so many rows below and above.
    fn carried(&mut self, (below, above): (usize, usize), set: &PolarSet) {
        let (first, last) = (set.alpha[0], set.alpha[set.alpha.len() - 1]);
        if above > 0 {
            self.above = Some(self.above.map_or(last, |a| a.min(last)));
        }
        if below > 0 {
            self.below = Some(self.below.map_or(first, |a| a.max(first)));
        }
    }

    /// The line for stderr.
    #[must_use]
    pub fn note(&self) -> String {
        let end = |at: Option<f64>, way: &str| at.map(|a| format!("{way} {a} deg"));
        let ends = [end(self.above, "above"), end(self.below, "below")];
        let ends: Vec<String> = ends.into_iter().flatten().collect();
        let left = match self.left {
            0 => String::new(),
            n => format!(
                "; {n} of {} polars end before their section stalls and stay as they are",
                self.count
            ),
        };
        format!(
            "{} the polars are made up, by Viterna and Corrigan's formulas to a flat plate's at \
             90 deg{left}",
            ends.join(" and ")
        )
    }

    /// `extended_polars` of the JSON.
    #[must_use]
    pub fn json(&self) -> Value {
        json!({
            "above": self.above.map(number),
            "below": self.below.map(number),
            "left": self.left,
        })
    }
}

/// A flap table with all its polars carried on, or as it is when they don't
/// all go on the same way: their rows must stay at the same angles.
fn flap_table(table: &FlapTable, extended: &mut Extended) -> FlapTable {
    let deflections = table.deflections().to_vec();
    let own: Vec<PolarSet> = (deflections.iter())
        .map(|&d| table.polar_at(d).expect("its own deflection"))
        .collect();
    extended.count += own.len();
    let on: Option<Vec<_>> = own.iter().map(|p| p.extended(PLATE_CD).ok()).collect();
    let on = on.filter(|on| {
        let ends = (on[0].below, on[0].above);
        on.iter().all(|e| (e.below, e.above) == ends)
    });
    let Some(on) = on else {
        extended.left += own.len();
        return table.clone();
    };
    extended.carried((on[0].below, on[0].above), &own[0]);
    let polars = on.into_iter().map(|e| e.set).collect();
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
        return Err(
            "--extend-polars: no polar ends past its section's stall and before 90 deg, so none \
             can be carried on"
                .to_string(),
        );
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
