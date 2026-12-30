//! `volar derivs --wake-cores` (T3016): where the vortex cores of one
//! surface's wake reach another surface (`volar check`'s note, T2675), the
//! neutral point without them beside the listing's.

use serde_json::{Value, json};
use volar_aero::StabilitySummary;
use volar_geom::wake_cores::{WakeCore, core_numbers};
use volar_io::avl::{AvlFile, VortexCore};

use crate::modes_json::number;

/// A neutral point and what the static margin is taken with.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Neutral {
    /// `Xnp`; `None` without a lift slope.
    pub xnp: Option<f64>,
    /// The case's center of gravity (Xref).
    pub xref: f64,
    /// The reference chord.
    pub cref: f64,
}

impl Neutral {
    /// That of a case's `summary` about `xref`.
    #[must_use]
    pub fn of(summary: &StabilitySummary, xref: f64, cref: f64) -> Self {
        Self {
            xnp: summary.neutral_point,
            xref,
            cref,
        }
    }

    /// How far the center of gravity is ahead of the neutral point, over
    /// `Cref`.
    #[must_use]
    pub fn margin(&self) -> Option<f64> {
        self.xnp.map(|xnp| (xnp - self.xref) / self.cref)
    }
}

/// The least shift of the neutral point (over `Cref`) that [`note`] tells.
pub const NOTED: f64 = 0.02;

/// The note of `volar modes` and `locus` (T3755): `cores` move the neutral
/// point from `bare` to `listed`; `None` for less than [`NOTED`].
#[must_use]
pub fn note(cores: &[WakeCore], listed: Neutral, bare: Neutral) -> Option<String> {
    let (with, without) = (listed.xnp?, bare.xnp?);
    let shift = (with - without) / listed.cref;
    if cores.is_empty() || shift.is_nan() || shift.abs() < NOTED {
        return None;
    }
    let pairs = cores.iter().map(|c| {
        format!(
            "{} inside the vortex cores of {}'s wake",
            c.downstream, c.upstream
        )
    });
    Some(format!(
        "{}: they move the neutral point {:.1} % of Cref {} (Xnp {with:.6}, without them \
         {without:.6}), and the short period with it; see volar derivs --wake-cores",
        pairs.collect::<Vec<_>>().join(", "),
        100.0 * shift.abs(),
        if shift < 0.0 { "forward" } else { "aft" },
    ))
}

/// `file` with no cores about its vortices: a `CORE` line of 0 0 and its own
/// factor for the bodies' sources, which are no wake.
#[must_use]
pub fn without_cores(file: &AvlFile) -> AvlFile {
    let mut bare = file.clone();
    bare.header.core = Some(VortexCore {
        chord_factor: 0.0,
        width_factor: 0.0,
        source_factor: file.header.core_used().source_factor,
    });
    bare
}

/// The block under the listing of run case `case`: the surfaces that the
/// cores of a wake reach, and the listing's neutral point beside that
/// without cores; a line alone where they reach none.
#[must_use]
pub fn text(
    case: usize,
    cores: &[WakeCore],
    both: Option<(Neutral, Neutral, VortexCore)>,
) -> String {
    let mut out = format!(
        " {}\n Vortex cores of the wakes of run case {case} (VOLAR's own)\n\n",
        "-".repeat(63)
    );
    let Some((listed, bare, core)) = both else {
        return out + "  No surface lies inside the vortex cores of another one's wake.\n";
    };
    for c in cores {
        out += &format!(
            "  The wake of {} passes {:.4} from {}, inside its cores (radius up to {:.4}).\n",
            c.upstream, c.height, c.downstream, c.radius
        );
    }
    let cell = |v: Option<f64>| v.map_or_else(|| "-".to_string(), |v| format!("{v:.6}"));
    let line = format!("with CORE {}", core_numbers(core));
    let width = line.len();
    out += &format!("\n  {:<width$}{:>14}{:>16}\n", "", "Xnp", "static margin");
    for (name, n) in [("as listed", &listed), (&line[..], &bare)] {
        out += &format!(
            "  {name:<width$}{:>14}{:>16}\n",
            cell(n.xnp),
            cell(n.margin())
        );
    }
    if let (Some(with), Some(without)) = (listed.xnp, bare.xnp) {
        let moved = with - without;
        let way = if moved < 0.0 { "forward" } else { "aft" };
        out += &format!(
            "\n  The cores move the neutral point {:.6} {way}, {:.2} % of Cref.\n",
            moved.abs(),
            100.0 * moved.abs() / listed.cref
        );
    }
    out
}

/// The same for `--json`: `pairs`, a list of those surfaces, and
/// `neutral_point` and `static_margin` without cores, null where `pairs` is
/// empty or no lift slope is left.
#[must_use]
pub fn json(cores: &[WakeCore], bare: Option<Neutral>) -> Value {
    let pairs = cores.iter().map(|c| {
        json!({
            "upstream": c.upstream,
            "downstream": c.downstream,
            "height": number(c.height),
            "radius": number(c.radius),
        })
    });
    let of = |v: Option<f64>| v.map_or(Value::Null, number);
    json!({
        "pairs": pairs.collect::<Vec<_>>(),
        "neutral_point": of(bare.and_then(|b| b.xnp)),
        "static_margin": of(bare.and_then(|b| b.margin())),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const CORE: VortexCore = VortexCore {
        chord_factor: 0.0,
        width_factor: 0.0,
        source_factor: 1.5,
    };

    fn at(xnp: Option<f64>) -> Neutral {
        Neutral {
            xnp,
            xref: 0.5,
            cref: 2.0,
        }
    }

    fn wake() -> WakeCore {
        WakeCore {
            upstream: "Wing".into(),
            downstream: "Tail".into(),
            height: 0.25,
            radius: 1.0,
            strip_width: Some(0.125),
            clear: CORE,
        }
    }

    #[test]
    fn the_block_says_which_way_the_cores_move_it() {
        for (with, without, words) in [
            (1.0, 1.25, "0.250000 forward, 12.50 % of Cref."),
            (1.25, 1.0, "0.250000 aft, 12.50 % of Cref."),
        ] {
            let both = Some((at(Some(with)), at(Some(without)), CORE));
            let want = format!(
                " {}\n Vortex cores of the wakes of run case 3 (VOLAR's own)\n\n  \
                 The wake of Wing passes 0.2500 from Tail, inside its cores (radius up to 1.0000).\n\n                   \
                 \u{20}          Xnp   static margin\n  \
                 as listed              {with:.6}        {:.6}\n  \
                 with CORE 0 0 1.5      {without:.6}        {:.6}\n\n  \
                 The cores move the neutral point {words}\n",
                "-".repeat(63),
                (with - 0.5) / 2.0,
                (without - 0.5) / 2.0,
            );
            assert_eq!(text(3, &[wake()], both), want);
        }
    }

    #[test]
    fn the_note_starts_at_two_percent() {
        // Cref 2: the shift is half the difference.
        let near = |with: f64| note(&[wake()], at(Some(with)), at(Some(1.0)));
        assert_eq!(near(1.03), None);
        assert_eq!(near(0.97), None);
        assert_eq!(near(f64::NAN), None);
        let words = "Tail inside the vortex cores of Wing's wake: they move the neutral point";
        for (with, tells) in [
            (1.25, "12.5 % of Cref aft (Xnp 1.250000,"),
            (0.75, "12.5 % of Cref forward (Xnp 0.750000,"),
        ] {
            let got = near(with).unwrap();
            assert!(
                got.starts_with(&format!("{words} {tells} without them 1.000000)")),
                "{got}"
            );
        }
        let two = note(&[wake(), wake()], at(Some(1.5)), at(Some(1.0))).unwrap();
        assert!(two.starts_with(&format!(
            "Tail inside the vortex cores of Wing's wake, {words}"
        )));
        assert_eq!(note(&[], at(Some(1.5)), at(Some(1.0))), None);
        assert_eq!(note(&[wake()], at(None), at(Some(1.0))), None);
        assert_eq!(note(&[wake()], at(Some(1.0)), at(None)), None);
    }

    #[test]
    fn no_lift_slope_and_no_cores() {
        let none = text(1, &[wake()], Some((at(None), at(Some(1.0)), CORE)));
        let row = |name: &str| none.lines().find(|l| l.starts_with(name)).unwrap();
        let cells: Vec<&str> = row("  as listed").split_whitespace().collect();
        assert_eq!(cells, ["as", "listed", "-", "-"]);
        assert!(!none.contains("The cores move"), "{none}");
        let apart = text(1, &[], None);
        assert!(
            apart.ends_with(
                "\n\n  No surface lies inside the vortex cores of another one's wake.\n"
            ),
            "{apart}"
        );
        assert_eq!(
            json(&[], None),
            json!({"pairs": [], "neutral_point": null, "static_margin": null})
        );
        let pair = json!({"upstream": "Wing", "downstream": "Tail", "height": 0.25, "radius": 1.0});
        assert_eq!(
            json(&[wake()], Some(at(Some(1.0)))),
            json!({"pairs": [pair], "neutral_point": 1.0, "static_margin": 0.25})
        );
        assert_eq!(
            json(&[wake()], Some(at(None)))["static_margin"],
            Value::Null
        );
    }
}
