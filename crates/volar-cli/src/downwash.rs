//! The flow at each surface that lies behind another one, by where it comes
//! from (T3255): the block of `volar solve --elements=normalwash` and `volar
//! trim`'s, the VS Code extension's "Downwash by source" table (T3250) as
//! text.

use volar_aero::lag::NormalwashParts;
use volar_aero::outsurf::{StripForceRow, SurfaceStrips};
use volar_geom::mesh::Mesh;

/// One source's flow at one surface, as an angle in degrees along the
/// surface's own normal (negative for the downwash of a wing on a tail).
#[derive(Debug, Clone, PartialEq)]
pub struct Source {
    /// The surface with the flow: `Stab`.
    pub surface: String,
    /// Where it comes from: `the flight speed`, `the controls`, a surface's
    /// name, `the bodies` or `itself`.
    pub from: String,
    /// The average over the chord and by strip area.
    pub average: f64,
    /// The lowest strip's.
    pub lowest: f64,
    /// The highest strip's.
    pub highest: f64,
}

impl Source {
    /// `Stab from Wing`, the row's name in the block.
    fn name(&self) -> String {
        format!("{} from {}", self.surface, self.from)
    }

    /// The three angles as the block prints them, 3 decimals and no `-0.000`.
    fn cells(&self) -> [String; 3] {
        [self.average, self.lowest, self.highest].map(|v| {
            let v = if v.abs() < 5e-4 { 0.0 } else { v };
            format!("{v:.3}")
        })
    }
}

/// The average of `value` over the strips `rows` by their area, the lowest
/// and the highest.
fn spread(rows: &[StripForceRow], value: impl Fn(usize) -> f64) -> [f64; 3] {
    let (mut sum, mut area) = (0.0, 0.0);
    let (mut low, mut high) = (f64::INFINITY, f64::NEG_INFINITY);
    for (j, row) in rows.iter().enumerate() {
        let v = value(j);
        sum += row.area * v;
        area += row.area;
        (low, high) = (low.min(v), high.max(v));
    }
    [sum / area, low, high]
}

/// The sources of the flow at every surface of `mesh` that lies behind
/// another one: its leading edge aft of the other's trailing edge, both
/// averaged by strip area; `None` when there is no such surface. A mirrored
/// surface counts with its original as one source, and is left out itself when
/// its angles read the same; so is a source that reads 0 at every strip.
#[must_use]
pub fn sources(
    mesh: &Mesh,
    blocks: &[SurfaceStrips<'_>],
    parts: &NormalwashParts,
) -> Option<Vec<Source>> {
    let original = |k: usize| mesh.image_of(k).unwrap_or(k);
    let loaded = |k: usize| blocks[k].n_chord > 0 && !blocks[k].strips.is_empty();
    let front = |k: usize| spread(&blocks[k].strips, |j| blocks[k].strips[j].le[0])[0];
    let back = |k: usize| {
        let of = |j: usize| blocks[k].strips[j].le[0] + blocks[k].strips[j].chord;
        spread(&blocks[k].strips, of)[0]
    };
    let all = 0..blocks.len();
    let behind: Vec<usize> = all
        .clone()
        .filter(|&i| {
            let before = |k: usize| loaded(k) && original(k) != original(i) && back(k) < front(i);
            loaded(i) && all.clone().any(before)
        })
        .collect();
    if behind.is_empty() {
        return None;
    }
    let at = |i: usize| -> Vec<Source> {
        let block = &blocks[i];
        // The chord's average of `list` at strip `j`, in degrees.
        let degrees = |list: &[f64], j: usize| {
            let strip = &mesh.strips[block.first_strip - 1 + j];
            let values = &list[strip.first_vortex..strip.first_vortex + strip.n_vortices];
            (values.iter().sum::<f64>() / values.len() as f64).to_degrees()
        };
        let of = |name: &str, value: &dyn Fn(usize) -> f64| {
            let [average, lowest, highest] = spread(&block.strips, value);
            Source {
                surface: blocks[i].surface.name.to_string(),
                from: name.to_string(),
                average,
                lowest,
                highest,
            }
        };
        let from = |name: &str, source: usize| {
            of(name, &|j| {
                all.clone()
                    .filter(|&k| original(k) == source)
                    .map(|k| degrees(&parts.surfaces[k], j))
                    .sum()
            })
        };
        let mut list = vec![
            of("the flight speed", &|j| degrees(&parts.onset, j)),
            of("the controls", &|j| degrees(&parts.controls, j)),
        ];
        let others = all
            .clone()
            .filter(|&k| original(k) == k && k != original(i));
        list.extend(others.map(|k| from(blocks[k].surface.name, k)));
        list.push(of("the bodies", &|j| degrees(&parts.bodies, j)));
        list.push(from("itself", original(i)));
        list.retain(|s| s.cells().iter().any(|c| c != "0.000"));
        list
    };
    let read = |list: &[Source]| -> Vec<(String, [String; 3])> {
        list.iter().map(|s| (s.from.clone(), s.cells())).collect()
    };
    let mut out = Vec::new();
    for i in behind {
        let own = at(i);
        if original(i) == i || read(&own) != read(&at(original(i))) {
            out.extend(own);
        }
    }
    Some(out)
}

/// [`sources`] as the JSON's `downwash` (T3258): an object per source with
/// every digit of the three angles, `null` where no surface lies behind
/// another one.
#[must_use]
pub fn json(sources: Option<&[Source]>) -> serde_json::Value {
    let row = |s: &Source| {
        serde_json::json!({
            "surface": s.surface,
            "from": s.from,
            "average": s.average,
            "lowest": s.lowest,
            "highest": s.highest,
        })
    };
    sources.map_or(serde_json::Value::Null, |list| {
        list.iter().map(row).collect()
    })
}

/// [`sources`]' block of run case `case`, a line of dashes above it.
#[must_use]
pub fn text(case: usize, sources: Option<&[Source]>) -> String {
    let mut out = format!(
        " {}\n Downwash by source of run case {case} (degrees along the surface's normal; VOLAR's own)\n\n",
        "-".repeat(63)
    );
    match sources {
        None => out += "  Nothing upstream: no surface of this model lies behind another one\n",
        Some([]) => {
            out += "  Every source reads 0 at the surfaces that lie behind another one\n";
        }
        Some(list) => {
            let width = list.iter().map(|s| s.name().chars().count()).max();
            let width = width.unwrap_or(0);
            let mut line = |name: &str, [a, b, c]: [&str; 3]| {
                out += &format!("  {name:<width$} {a:>10} {b:>10} {c:>10}\n");
            };
            line("", ["average", "lowest", "highest"]);
            for s in list {
                let [a, b, c] = s.cells();
                line(&s.name(), [&a, &b, &c]);
            }
        }
    }
    out
}
