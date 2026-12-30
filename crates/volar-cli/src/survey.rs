//! `volar survey` (T2792): where its points come from, its CSV and its
//! JSON, and the JSON of `volar pressures` (T2802).

use std::path::Path;

use serde_json::{Value, json};
use volar_aero::oml::OmlSurface;
use volar_aero::{OffBodyVelocity, OperatingPoint, Prepared, SolveError, SurveyState};
use volar_geom::Vec3;
use volar_geom::mesh::Mesh;
use volar_io::avl::AvlFile;

use crate::modes_json::number;
use crate::strip_polars::strip_runs;

/// What `volar survey` prints: AVL's listing, `--csv`, `--json` (T2793) or
/// `--vtk` (T2803), which needs to know how the points hang together.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SurveyFormat {
    Listing,
    Csv,
    Json,
    Vtk(Vec<Shape>),
}

/// How some of the survey's points, one after the other, hang together: on
/// their own (`--points`), along a line, or as a patch of `n` rows of `m`
/// points.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shape {
    Points(usize),
    Line(usize),
    Patch(usize, usize),
}

/// The points a `--line` option names: `count` from one point to another,
/// both included.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Line {
    pub ends: [Vec3; 2],
    pub count: usize,
}

/// The points a `--grid` option names: corners 1 to 4 around a flat or
/// warped patch, `counts[0]` points from corner 1 to 2 (and 4 to 3) and
/// `counts[1]` from corner 2 to 3 (and 1 to 4).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Patch {
    pub corners: [Vec3; 4],
    pub counts: [usize; 2],
}

/// `X,Y,Z`: three finite numbers.
fn point(s: &str) -> Result<Vec3, String> {
    let v: Vec<f64> = s
        .split(',')
        .map(|n| {
            let v: f64 = n
                .trim()
                .parse()
                .map_err(|_| format!("'{}' is not a number", n.trim()))?;
            v.is_finite()
                .then_some(v)
                .ok_or_else(|| format!("'{}' is not finite", n.trim()))
        })
        .collect::<Result<_, _>>()?;
    match v[..] {
        [x, y, z] => Ok(Vec3::new(x, y, z)),
        _ => Err(format!("'{s}' has {} numbers, not x,y,z", v.len())),
    }
}

/// A count of points between two ends.
fn count(s: &str) -> Result<usize, String> {
    match s.trim().parse() {
        Ok(n) if n >= 2 => Ok(n),
        _ => Err(format!("'{s}' is not a whole number from 2 up")),
    }
}

/// `--line X,Y,Z:X,Y,Z:N`.
///
/// # Errors
/// What is wrong with the option's value.
pub fn line_arg(s: &str) -> Result<Line, String> {
    match s.split(':').collect::<Vec<_>>()[..] {
        [a, b, n] => Ok(Line {
            ends: [point(a)?, point(b)?],
            count: count(n)?,
        }),
        _ => Err("give FROM:TO:COUNT, such as 0,0,1:4,0,1:9".into()),
    }
}

/// `--grid X,Y,Z:X,Y,Z:X,Y,Z:X,Y,Z:N:M`.
///
/// # Errors
/// What is wrong with the option's value.
pub fn grid_arg(s: &str) -> Result<Patch, String> {
    match s.split(':').collect::<Vec<_>>()[..] {
        [a, b, c, d, n, m] => Ok(Patch {
            corners: [point(a)?, point(b)?, point(c)?, point(d)?],
            counts: [count(n)?, count(m)?],
        }),
        _ => Err(
            "give the four corners in order around the patch, then the two counts: \
                  P1:P2:P3:P4:N:M"
                .into(),
        ),
    }
}

impl Line {
    /// The points, spaced evenly.
    #[must_use]
    pub fn points(&self) -> Vec<Vec3> {
        volar_aero::offbody::line_points(self.ends[0], self.ends[1], self.count)
    }
}

impl Patch {
    /// The points: those from corner 1 to 4 first, then the next row.
    #[must_use]
    pub fn points(&self) -> Vec<Vec3> {
        volar_aero::offbody::grid_points(&self.corners, self.counts[0], self.counts[1])
    }
}

/// The points of a file: one to a line, three numbers apart by blanks,
/// commas or tabs (more columns are left alone, so a CSV this command wrote
/// can be read again); blank lines, what follows `!` or `#`, and a first
/// line of column names are passed over. (AVL's `R` passes over every line
/// it can't read; this names it.)
///
/// # Errors
/// `file:line:` and what is wrong, or that the file can't be read or holds
/// no points.
pub fn read_points(path: &Path) -> Result<Vec<Vec3>, String> {
    let name = path.display();
    let bytes = crate::input::read(path).map_err(|e| format!("can't read {name}: {e}"))?;
    let text = volar_io::text::decode(&bytes).text;
    let mut out = Vec::new();
    let mut first = true;
    for (k, line) in text.lines().enumerate() {
        let line = line.split(['!', '#']).next().unwrap_or("").trim();
        if line.is_empty() {
            continue;
        }
        let heading = std::mem::take(&mut first);
        let fields: Vec<&str> = line
            .split([',', ' ', '\t'])
            .map(str::trim)
            .filter(|f| !f.is_empty())
            .collect();
        if heading && fields.len() >= 3 && fields[..3].iter().all(|f| f.parse::<f64>().is_err()) {
            continue;
        }
        if fields.len() < 3 {
            return Err(format!(
                "{name}:{}: a point needs three numbers x y z, not {}",
                k + 1,
                fields.len()
            ));
        }
        out.push(point(&fields[..3].join(",")).map_err(|e| format!("{name}:{}: {e}", k + 1))?);
    }
    if out.is_empty() {
        return Err(format!("{name} holds no points"));
    }
    Ok(out)
}

/// The velocity at each of `points` in the solved state `point`, from a
/// setup about that state's Mach number and reference point.
///
/// # Errors
/// When the solver stops.
pub fn velocities(
    prep: &Prepared,
    file: &AvlFile,
    mesh: &Mesh,
    point: &OperatingPoint,
    deldes: &[f64],
    points: &[Vec3],
) -> Result<Vec<OffBodyVelocity>, SolveError> {
    // A thousand points at a time (the matrices grow with points times
    // vortices), and never as many as there are vortices: AVL's VVOR
    // would take them for control points and use other vortex cores.
    let n = mesh.vortices.len();
    let size = if n == 1000 { 999 } else { 1000 };
    let mut v = Vec::with_capacity(points.len());
    for part in points.chunks(size) {
        let (one, rest) = part.split_at(usize::from(part.len() == n));
        for some in [one, rest] {
            let m = prep.off_body_matrices(&file.header, mesh, point.xyz_ref, some);
            v.extend(prep.off_body_velocities(mesh, point, deldes, &m)?);
        }
    }
    Ok(v)
}

/// Why `volar pressures` refuses the file `name`: the surfaces of `mesh`
/// built from a part of their airfoils' x range.
#[must_use]
pub fn no_pressures(name: &str, mesh: &Mesh) -> String {
    let part = mesh.surfaces.iter().filter(|s| !s.full_airfoil_range);
    let names: Vec<&str> = part.map(|s| s.name.trim()).collect();
    format!(
        "{name} has no surface pressures: only a part of the airfoils' x range is used on {}",
        names.join(", ")
    )
}

/// What `volar pressures` says when some of the `surfaces` have no pressure
/// (T3645): their strips (from 1) whose outline or pressures are NaN, as AVL's
/// `cpoml.dat` has them too, and the sections without an airfoil at those
/// strips' ends, which take an outline that an earlier surface left
/// (`volar_geom::input::thickness_leftover_warnings`). `None` when every
/// element has its numbers.
#[must_use]
pub fn nan_note(file: &AvlFile, mesh: &Mesh, surfaces: &[OmlSurface]) -> Option<String> {
    let mut places: Vec<String> = Vec::new();
    let mut bare: Vec<String> = Vec::new();
    // The file's surface of a mesh surface: an image follows its own.
    let mut parents = 0;
    for (of, s) in mesh.surfaces.iter().zip(surfaces) {
        parents += usize::from(!of.reflected);
        let no_number = |e: &[f64; 8]| e.iter().any(|x| x.is_nan());
        let mut strips: Vec<usize> = s
            .ids
            .iter()
            .zip(&s.elements)
            .filter(|(_, e)| no_number(e))
            .map(|(id, _)| id[0])
            .collect();
        strips.sort_unstable();
        strips.dedup();
        if strips.is_empty() {
            continue;
        }
        let from_one: Vec<usize> = strips.iter().map(|j| j + 1).collect();
        places.push(format!("{} of {}", strip_runs(&from_one), s.name.trim()));
        let Some(parent) = file.surfaces.get(parents.wrapping_sub(1)) else {
            continue;
        };
        for j in strips {
            let k = j - of.first_strip;
            let before = of.section_edges.iter().rposition(|&e| e <= k);
            let after = of.section_edges.iter().position(|&e| e > k);
            for n in before.into_iter().chain(after) {
                if parent.sections.get(n).is_some_and(|c| c.airfoil.is_none()) {
                    let name = format!("section {} of {}", n + 1, parent.name.trim());
                    if !bare.contains(&name) {
                        bare.push(name);
                    }
                }
            }
        }
    }
    if places.is_empty() {
        return None;
    }
    let mut note = format!(
        "no pressures (NaN, as in AVL's cpoml.dat) on {}: the airfoils' outline has no numbers there",
        places.join(" and ")
    );
    if !bare.is_empty() {
        let own = ["its own airfoil", "their own airfoils"][usize::from(bare.len() > 1)];
        note += &format!(
            "; give {} {own} (NACA 0000 is the flat plate the forces take there)",
            bare.join(" and ")
        );
    }
    Some(note)
}

/// What the solve with `--elements=pressure` says of the pressures it can't
/// give (T3647): [`no_pressures`] or [`nan_note`], after the model's `name`.
#[must_use]
pub fn pressure_note(name: &str, file: &AvlFile, mesh: &Mesh, dcp: &[f64]) -> Option<String> {
    match volar_aero::oml::oml_surfaces(mesh, dcp) {
        Ok(surfaces) => nan_note(file, mesh, &surfaces).map(|n| format!("{name}: {n}")),
        Err(_) => Some(no_pressures(name, mesh)),
    }
}

/// The survey as CSV, each number in the shortest form that reads back to
/// the same bits: the point, the velocity over the freestream speed and its
/// size, the Mach number, the flow angles in degrees (`atan2(vz, vx)` and
/// `atan2(vy, vx)`) and `1 - v^2`.
#[must_use]
pub fn survey_csv(state: &SurveyState, points: &[Vec3], velocities: &[OffBodyVelocity]) -> String {
    let mut out = String::from("x,y,z,vx,vy,vz,v,mach,alpha_deg,beta_deg,cp0\n");
    for (p, v) in points.iter().zip(velocities) {
        let row = volar_aero::offbody::survey_row(state.mach, *p, v);
        let row = row.map(volar_io::text::csv_number);
        out += &row.join(",");
        out.push('\n');
    }
    out
}

/// The survey as a VTK legacy `PolyData` file for `ParaView` (T2803): the
/// points with [`survey_csv`]'s numbers as point values (`velocity` as a
/// vector), a vertex per point of a file, a line per `--line` and the quads
/// of every `--grid`.
///
/// # Panics
/// If the `shapes` don't have as many points as there are.
#[must_use]
pub fn survey_vtk(
    state: &SurveyState,
    points: &[Vec3],
    velocities: &[OffBodyVelocity],
    shapes: &[Shape],
) -> String {
    let num = volar_io::vtk::number;
    let rows: Vec<[f64; 11]> = points
        .iter()
        .zip(velocities)
        .map(|(p, v)| volar_aero::offbody::survey_row(state.mach, *p, v))
        .collect();
    let n = rows.len();
    let mut cells: [Vec<Vec<usize>>; 3] = Default::default();
    let mut at = 0;
    for shape in shapes {
        match *shape {
            Shape::Points(k) => {
                cells[0].extend((at..at + k).map(|i| vec![i]));
                at += k;
            }
            Shape::Line(k) => {
                cells[1].push((at..at + k).collect());
                at += k;
            }
            Shape::Patch(k, m) => {
                for i in 1..k {
                    for j in 1..m {
                        let (a, b) = (at + (i - 1) * m + j - 1, at + i * m + j - 1);
                        cells[2].push(vec![a, b, b + 1, a + 1]);
                    }
                }
                at += k * m;
            }
        }
    }
    assert_eq!(at, n, "the shapes hold every point");
    let mut out = format!(
        "# vtk DataFile Version 3.0\nVOLAR flow survey\nASCII\nDATASET POLYDATA\n\
         POINTS {n} double\n"
    );
    let vector = |r: &[f64]| r.iter().map(|x| num(*x)).collect::<Vec<_>>().join(" ") + "\n";
    out.extend(rows.iter().map(|r| vector(&r[..3])));
    for (name, cells) in ["VERTICES", "LINES", "POLYGONS"].iter().zip(&cells) {
        if cells.is_empty() {
            continue;
        }
        let size: usize = cells.iter().map(|c| c.len() + 1).sum();
        out += &format!("{name} {} {size}\n", cells.len());
        for c in cells {
            out += &c.len().to_string();
            out.extend(c.iter().map(|i| format!(" {i}")));
            out.push('\n');
        }
    }
    out += &format!("POINT_DATA {n}\nVECTORS velocity double\n");
    out.extend(rows.iter().map(|r| vector(&r[3..6])));
    let names = ["speed", "mach", "alpha_deg", "beta_deg", "cp0"];
    for (k, name) in names.iter().enumerate() {
        out += &format!("SCALARS {name} double 1\nLOOKUP_TABLE default\n");
        out.extend(rows.iter().map(|r| vector(&r[6 + k..=6 + k])));
    }
    out
}

/// Put the solved `state` and the `reference` values into the JSON object
/// `head`, as `volar solve --json` names and rounds them.
pub fn add_state(head: &mut Value, state: &SurveyState) {
    // Divided, as AVL and `volar solve --json` have it.
    let degrees = |a: f64| number(a / (std::f64::consts::PI / 180.0));
    head["state"] = json!({
        "alpha": degrees(state.alpha),
        "beta": degrees(state.beta),
        "Mach": number(state.mach),
    });
    head["reference"] = json!({
        "Sref": number(state.refs.sref),
        "Cref": number(state.refs.cref),
        "Bref": number(state.refs.bref),
        "xyz": state.xyz_ref.iter().map(|x| number(*x)).collect::<Vec<_>>(),
    });
}

/// `volar pressures --json`'s object (T2802): `head` as in [`survey_json`]
/// with the solved `state`, the `reference` values, the surfaces' names and
/// one object per vortex element in the mesh's order, the numbers of
/// [`volar_aero::oml::oml_csv`] (docs/schema/pressures.schema.json).
#[must_use]
pub fn pressures_json(mut head: Value, state: &SurveyState, surfaces: &[OmlSurface]) -> Value {
    add_state(&mut head, state);
    head["surfaces"] = surfaces.iter().map(|s| s.name.trim()).collect();
    let mut elements: Vec<(usize, Value)> = Vec::new();
    for (k, s) in surfaces.iter().enumerate() {
        for (&[strip, vortex], e) in s.ids.iter().zip(&s.elements) {
            // The lower side is 0, the upper one 1.
            let side = |i: usize| {
                let point = [e[i], e[2 + i], e[4 + i]].map(number);
                json!({"point": point, "cp": number(e[6 + i])})
            };
            let one = json!({
                "surface": k,
                "strip": strip,
                "vortex": vortex,
                "lower": side(0),
                "upper": side(1),
            });
            elements.push((vortex, one));
        }
    }
    elements.sort_by_key(|e| e.0);
    head["elements"] = elements.into_iter().map(|e| e.1).collect();
    head
}

/// `volar survey --json`'s object (T2793): `head` (the file, the run file,
/// the case, its title and the design variables) with the solved `state`,
/// the `reference` values and one object per point, the numbers of
/// [`survey_csv`] (docs/schema/survey.schema.json).
#[must_use]
pub fn survey_json(
    mut head: Value,
    state: &SurveyState,
    points: &[Vec3],
    velocities: &[OffBodyVelocity],
) -> Value {
    let list = |v: &[f64]| v.iter().map(|x| number(*x)).collect::<Vec<_>>();
    add_state(&mut head, state);
    let one = |(p, v): (&Vec3, &OffBodyVelocity)| {
        let r = volar_aero::offbody::survey_row(state.mach, *p, v);
        json!({
            "point": list(&r[..3]),
            "velocity": list(&r[3..6]),
            "speed": number(r[6]),
            "Mach": number(r[7]),
            "alpha": number(r[8]),
            "beta": number(r[9]),
            "cp0": number(r[10]),
        })
    };
    head["points"] = points.iter().zip(velocities).map(one).collect();
    head
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn options_name_what_is_wrong() {
        let l = line_arg("0,0,1:4,0,1:5").unwrap();
        assert_eq!(l.points().len(), 5);
        assert_eq!(l.points()[1], Vec3::new(1.0, 0.0, 1.0));
        for (bad, why) in [
            ("0,0,1:4,0,1", "FROM:TO:COUNT"),
            ("0,0,1:4,0,1:1", "'1' is not a whole number from 2 up"),
            ("0,0,1:4,0,1:2.5", "'2.5' is not a whole number from 2 up"),
            ("0,0:4,0,1:3", "'0,0' has 2 numbers, not x,y,z"),
            ("0,0,a:4,0,1:3", "'a' is not a number"),
            ("0,0,inf:4,0,1:3", "'inf' is not finite"),
            ("", "FROM:TO:COUNT"),
        ] {
            assert!(line_arg(bad).unwrap_err().contains(why), "{bad}");
        }
        let g = grid_arg("0,0,0:1,0,0:1,1,0:0,1,0:2:3").unwrap();
        let at: Vec<[f64; 3]> = g.points().iter().map(|p| [p.x, p.y, p.z]).collect();
        assert_eq!(
            at,
            [
                [0.0, 0.0, 0.0],
                [0.0, 0.5, 0.0],
                [0.0, 1.0, 0.0],
                [1.0, 0.0, 0.0],
                [1.0, 0.5, 0.0],
                [1.0, 1.0, 0.0]
            ]
        );
        assert!(
            grid_arg("0,0,0:1,0,0:1,1,0:2:3")
                .unwrap_err()
                .contains("four corners")
        );
        assert!(
            grid_arg("0,0,0:1,0,0:1,1,0:0,1,0:2:0")
                .unwrap_err()
                .contains("'0'")
        );
    }
}
