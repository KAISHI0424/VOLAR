//! What `--extend-polars` (T3461) makes up of a state: the polars carried on
//! are `volar_aero::extend_polars`'.

use serde_json::{Value, json};
pub use volar_aero::extend_polars::{Extended, extended, made_up, own_ends};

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
