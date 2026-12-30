//! `volar derivs --trefftz-slopes` (T3151): the slopes of `CDff` and `e` of a
//! file with both symmetry planes on, whose listed ones AVL gets wrong
//! (`volar check`'s note, T3129).

use serde_json::{Value, json};
use volar_aero::tpforc::{FarField, FarFieldValues};
use volar_geom::input::BothPlanes;
use volar_io::avl::AvlFile;

use crate::modes_json::number;

/// Why the option has nothing to add to the listing of `file`; `None` where
/// it has.
#[must_use]
pub fn refused(file: &AvlFile) -> Option<&'static str> {
    let h = &file.header;
    if h.iysym == 0 || h.izsym == 0 {
        return Some(
            "iYsym and iZsym are not both on, so the listed slopes of CDff and e are right as they are",
        );
    }
    (BothPlanes::of(file).is_none())
        .then_some("the file has no controls and no design variables, so no such slopes are listed")
}

/// The block under the listing of run case `case`: per control and design
/// variable of `file` the slopes of `CDff` and `e` of `own` beside the
/// `listed` ones.
#[must_use]
pub fn text(case: usize, file: &AvlFile, own: &FarField, listed: &FarField) -> String {
    let (controls, designs) = (file.control_names(), file.design_names());
    let names = controls.iter().chain(&designs);
    let width = names.map(|n| n.chars().count()).max().unwrap_or(0).max(12);
    let mut out = format!(
        " {}\n Slopes of CDff and e with both symmetry planes of run case {case} (VOLAR's own)\n\n  \
         {:<width$}{:>13}{:>13}{:>13}{:>13}\n",
        "-".repeat(63),
        "",
        "CDff",
        "as listed",
        "e",
        "as listed",
    );
    for (what, names, own, listed) in [
        ("per degree", &controls, &own.d, &listed.d),
        ("per unit", &designs, &own.g, &listed.g),
    ] {
        if names.is_empty() {
            continue;
        }
        out += &format!("  {what}\n");
        for ((name, own), listed) in names.iter().zip(own).zip(listed) {
            out += &format!(
                "  {name:<width$}{:>13.7}{:>13.7}{:>13.6}{:>13.6}\n",
                own.cd, listed.cd, own.spanef, listed.spanef
            );
        }
    }
    out
}

/// The same for `--json`: `controls` and `designs`, each a list of `name`,
/// `CDff` and `e`.
#[must_use]
pub fn json(file: &AvlFile, own: &FarField) -> Value {
    let of = |names: &[&str], slopes: &[FarFieldValues]| -> Value {
        let each = names.iter().zip(slopes);
        each.map(|(name, s)| json!({"name": name, "CDff": number(s.cd), "e": number(s.spanef)}))
            .collect()
    };
    json!({
        "controls": of(&file.control_names(), &own.d),
        "designs": of(&file.design_names(), &own.g),
    })
}
