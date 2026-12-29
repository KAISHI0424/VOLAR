//! OPER's force options (`T`, `V` and `N` of its `O` menu, T2782, T3101) as
//! the commands name them: the words of the note on stderr, since AVL's
//! listings have no line for them, and the JSON's `force_options`.

use serde_json::{Value, json};
use volar_aero::{ForceOptions, NearField};

/// What `forces` switches, as the note after `volar COMMAND: note: with `
/// says it; empty when nothing is switched.
#[must_use]
pub fn words(forces: ForceOptions) -> Vec<&'static str> {
    let mut words = Vec::new();
    if forces.trailing_legs {
        words.push("the trailing legs' forces (OPER's option T)");
    }
    if !forces.viscous {
        words.push("no profile drag (V)");
    }
    if forces.near_field == NearField::Total {
        words.push("the bodies' velocity at the bound legs (N)");
    }
    words
}

/// Prints `command`'s note about `forces` on stderr, when one is switched.
pub fn note(command: &str, forces: ForceOptions) {
    let words = words(forces);
    if !words.is_empty() {
        crate::tell_line!("{command}: note: with {}", words.join(", "));
    }
}

/// Adds `force_options` to the JSON object `v`, only when one is switched.
pub fn add_json(v: &mut Value, forces: ForceOptions) {
    if forces != ForceOptions::default() {
        v["force_options"] = json!({
            "trailing_legs": forces.trailing_legs,
            "profile_drag": forces.viscous,
            "body_velocity": forces.near_field == NearField::Total,
        });
    }
}
