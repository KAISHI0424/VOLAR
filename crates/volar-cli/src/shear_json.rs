//! The per-case JSON of `volar shear --json` (T737; T2636 moved it from
//! the binary's solve.rs): a solved run case's shear and bending-moment
//! curves, so the Python module's `shear` gives the same numbers.

use serde_json::{Value, json};
use volar_aero::exec::{OperatingPoint, Solution};
use volar_aero::{
    AxisOptions, SurfaceShear, joints, references, shear_bending, torsion, total_force_values,
};
use volar_geom::mesh::Mesh;
use volar_io::avl::AvlFile;
use volar_io::text::six_digits;

use crate::modes_json::number;

/// `volar shear --json`'s object of run case `case` (from 1) of `file`
/// solved at `point`: the curves at full precision, each surface's
/// stations from its root to its tip, with the VM listing's header
/// numbers. With `torsion_at` (T2668) each station has its `torsion` too,
/// about that fraction of the strips' chords. T3963: `joints` has what the
/// outer panels of a wing in several surfaces hand over, when there are any.
pub fn shear_json(
    file: &AvlFile,
    mesh: &Mesh,
    case: usize,
    p: &OperatingPoint,
    solution: &Solution,
    torsion_at: Option<f64>,
) -> Value {
    let axes = AxisOptions::default();
    let refs = references(&file.header);
    let cnc: Vec<f64> = solution.strips.iter().map(|x| x.cnc).collect();
    let torsions = torsion_at.map(|at| torsion(mesh, &solution.strips, refs, at));
    let curves = shear_bending(mesh, &cnc, refs);
    let surfaces: Vec<Value> = mesh
        .surfaces
        .iter()
        .zip(&curves)
        .enumerate()
        .map(|(n, (surface, c))| {
            let stations: Vec<Value> = (c.stations())
                .enumerate()
                .map(|(k, x)| {
                    let mut v = json!({
                        "y": number(x.y),
                        "shear": number(x.shear),
                        "moment": number(x.moment),
                    });
                    if let Some(t) = &torsions {
                        v["torsion"] = number(t[n][k]);
                    }
                    v
                })
                .collect();
            json!({
                "name": surface.name,
                "image_of": mesh.image_of(n),
                "y_min": number(c.y_min),
                "y_max": number(c.y_max),
                "stations": stations,
            })
        })
        .collect();
    let mut v = json!({
        "case": case,
        "title": file.header.title,
        "Mach": number(p.mach),
        "alpha": number(p.alpha.to_degrees()),
        "beta": number(p.beta.to_degrees()),
        "CL": number(total_force_values(p, solution, refs, axes).cl),
        "Sref": number(refs.sref),
        "Bref": number(refs.bref),
        "surfaces": surfaces,
    });
    let joined: Vec<Value> = (joints(mesh, &curves, refs).iter())
        .map(|j| {
            json!({
                "inner": mesh.surfaces[j.inner].name,
                "outer": mesh.surfaces[j.outer].name,
                "y": number(j.y),
                "shear": number(j.shear),
                "moment": number(j.moment),
                "root_shear": number(j.root_shear),
                "root_moment": number(j.root_moment),
            })
        })
        .collect();
    if !joined.is_empty() {
        v["joints"] = joined.into();
    }
    v
}

/// T3963: a sentence for each place where a surface goes on from the tip of
/// another, with the root loads of the inner one that `volar shear`'s curves
/// leave out. The image's is there only where its numbers differ.
#[must_use]
pub fn joint_notes(file: &AvlFile, mesh: &Mesh, solution: &Solution) -> Vec<String> {
    let refs = references(&file.header);
    let cnc: Vec<f64> = solution.strips.iter().map(|x| x.cnc).collect();
    let curves: Vec<SurfaceShear> = shear_bending(mesh, &cnc, refs);
    let all = joints(mesh, &curves, refs);
    let text = six_digits;
    let same = |a: f64, b: f64| text(a.abs()) == text(b.abs());
    // A fin hands over nothing but round-off without a sideslip.
    let most = (curves.iter().map(|c| c.largest().0.abs())).fold(0.0, f64::max);
    (all.iter())
        .filter(|j| j.shear.abs().max(j.moment.abs()) > 1e-9 * most)
        .filter(|j| {
            let own = mesh.image_of(j.inner);
            let own = all.iter().find(|o| Some(o.inner) == own);
            own.is_none_or(|o| {
                !same(o.root_shear, j.root_shear) || !same(o.root_moment, j.root_moment)
            })
        })
        .map(|j| {
            let [inner, outer] = [j.inner, j.outer].map(|k| mesh.surfaces[k].name.trim());
            format!(
                "{outer} goes on from the tip of {inner} at 2Y/Bref = {}, and the curve of {inner} leaves out what it hands over there; with it the root of {inner} has Vz/(q*Sref) = {} and Mx/(q*Bref*Sref) = {}",
                text(j.y),
                text(j.root_shear),
                text(j.root_moment)
            )
        })
        .collect()
}
