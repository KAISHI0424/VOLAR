//! The per-case JSON of `volar solve --json` (T351; T2639 moved it from
//! the binary's solve.rs): a solved run case's forces, surfaces, strips
//! and Newton steps, so the Python module's `solve` gives the same JSON.

use serde_json::{Value, json};
use volar_aero::exec::{OperatingPoint, Solution, TrimStep};
use volar_aero::{AxisOptions, references, strip_force_blocks, total_force_values};
use volar_geom::mesh::Mesh;
use volar_io::avl::AvlFile;
use volar_io::case::RunFile;
use volar_io::run::tables::UNNAMED;

use crate::modes_json::number;

/// A run case solved at `point`, for [`solve_json`].
#[derive(Debug)]
pub struct SolvedCase<'a> {
    /// The run case, from 1.
    pub case: usize,
    /// Its title as the FT listing prints it ([`run_title`]).
    pub title: &'a str,
    pub point: &'a OperatingPoint,
    pub solution: &'a Solution,
    /// EXEC's Newton steps (a direct case's one step too, as AVL's X
    /// command takes it).
    pub steps: &'a [TrimStep],
    /// The design variables' values.
    pub deldes: &'a [f64],
    /// `--elements` (T1690): each strip's `dcp` and `x_c`, and (T2854)
    /// each body's `dcp`.
    pub elements: bool,
}

/// Run case `case`'s (from 1) title as the FT listing prints it.
pub fn run_title(run: &RunFile, case: usize) -> String {
    match run {
        RunFile::Read { tables, .. } => tables.titles[case - 1]
            .clone()
            .unwrap_or_else(|| UNNAMED.trim_start().to_string()),
        _ => UNNAMED.to_string(),
    }
}

/// `(name, value)` pairs as a JSON object of numbers, in order.
fn numbers(pairs: &[(&str, f64)]) -> Value {
    Value::Object(
        pairs
            .iter()
            .map(|(k, v)| ((*k).to_string(), number(*v)))
            .collect(),
    )
}

/// A case's `totals`: the FT listing's coefficients.
fn totals_of(v: &volar_aero::TotalForceValues) -> Value {
    numbers(&[
        ("CX", v.cx),
        ("CY", v.cy),
        ("CZ", v.cz),
        ("Cl", v.cl_roll),
        ("Cm", v.cm),
        ("Cn", v.cn),
        ("Cl'", v.cl_roll_s),
        ("Cn'", v.cn_s),
        ("CL", v.cl),
        ("CD", v.cd),
        ("CDvis", v.cdv),
        ("CDind", v.cdi),
        ("CLff", v.clff),
        ("CDff", v.cdff),
        ("CYff", v.cyff),
        ("e", v.e),
    ])
}

/// The FT coefficients of `solution` at `point`: the object `whole_angles`
/// of `--whole-angles` (T3234), with the keys of the case's `totals`.
#[must_use]
pub fn totals_json(file: &AvlFile, point: &OperatingPoint, solution: &Solution) -> Value {
    let refs = references(&file.header);
    totals_of(&total_force_values(
        point,
        solution,
        refs,
        AxisOptions::default(),
    ))
}

/// A case's `controls`: each one's name and deflection.
fn controls_of(file: &AvlFile, delcon: &[f64]) -> Value {
    file.control_names()
        .iter()
        .zip(delcon)
        .map(|(n, d)| json!({"name": n, "deflection": number(*d)}))
        .collect()
}

/// A case's `state`: the head of the FT listing.
fn state_of(v: &volar_aero::TotalForceValues) -> Value {
    numbers(&[
        ("alpha", v.alpha),
        ("beta", v.beta),
        ("Mach", v.mach),
        ("pb/2V", v.pb2v),
        ("qc/2V", v.qc2v),
        ("rb/2V", v.rb2v),
        ("p'b/2V", v.pb2v_s),
        ("r'b/2V", v.rb2v_s),
    ])
}

/// The object `whole_angle_trim` of `volar trim --whole-angles` (T3246):
/// `state`, `controls` and `totals` of `solution` at `point`, as the case
/// has them for AVL's own trim.
#[must_use]
pub fn state_json(file: &AvlFile, point: &OperatingPoint, solution: &Solution) -> Value {
    let refs = references(&file.header);
    let v = total_force_values(point, solution, refs, AxisOptions::default());
    json!({
        "state": state_of(&v),
        "controls": controls_of(file, &point.delcon),
        "totals": totals_of(&v),
    })
}

/// `volar solve --json`'s object of a run case of `file`: the raw numbers
/// the FT and FS listings print (and the C.P. as the MRF file writes it).
pub fn solve_json(file: &AvlFile, mesh: &Mesh, s: &SolvedCase<'_>) -> Value {
    let axes = AxisOptions::default();
    let refs = references(&file.header);
    let p = s.point;
    let v = total_force_values(p, s.solution, refs, axes);
    let designs: Vec<Value> = file
        .design_names()
        .iter()
        .zip(s.deldes)
        .map(|(n, d)| json!({"name": n, "deflection": number(*d)}))
        .collect();
    let surfaces: Vec<Value> = strip_force_blocks(mesh, s.solution, p.xyz_ref, axes.dir())
        .iter()
        .enumerate()
        .map(|(k, b)| {
            let r = &b.surface;
            let strips: Vec<Value> = b
                .strips
                .iter()
                .enumerate()
                .map(|(jj, t)| {
                    let mut o = numbers(&[
                        ("Xle", t.le[0]),
                        ("Yle", t.le[1]),
                        ("Zle", t.le[2]),
                        ("chord", t.chord),
                        ("area", t.area),
                        ("c_cl", t.cnc),
                        ("ai", t.dwwake),
                        ("cl_norm", t.cl_perp),
                        ("cl", t.cl),
                        ("cd", t.cd),
                        ("cdv", t.cdv),
                        ("cm_c4", t.cm_c4),
                        ("cm_LE", t.cm_le),
                        ("xcp", t.xcp_raw()),
                    ]);
                    o["number"] = json!(b.first_strip + jj);
                    // T1690: each vortex's Delta Cp (FE's dCp), front
                    // to back, with --elements.
                    if s.elements {
                        let st = &mesh.strips[b.first_strip - 1 + jj];
                        let range = st.first_vortex..st.first_vortex + st.n_vortices;
                        let dcp = &s.solution.dcp[range.clone()];
                        o["dcp"] = dcp.iter().map(|x| number(*x)).collect::<Vec<_>>().into();
                        // T1698: each vortex's chordwise place, the
                        // bound leg's midpoint (FE's X) from the leading
                        // edge over the chord.
                        o["x_c"] = mesh.vortices[range]
                            .iter()
                            .map(|v| number((0.5 * (v.left.x + v.right.x) - st.le.x) / st.chord))
                            .collect::<Vec<_>>()
                            .into();
                    }
                    o
                })
                .collect();
            let mut o = numbers(&[
                ("area", r.area),
                ("mean_chord", r.mean_chord),
                ("CL", r.cl),
                ("CD", r.cd),
                ("Cm", r.cm),
                ("CY", r.cy),
                ("CY_stability", r.cy_stability),
                ("Cn", r.cn),
                ("Cl", r.cl_roll),
                ("CDv", r.cdv),
                ("CL_surface", r.cl_local),
                ("CD_surface", r.cd_local),
            ]);
            o["name"] = json!(r.name);
            o["chordwise"] = json!(b.n_chord);
            o["image_of"] = json!(mesh.image_of(k));
            o["strips"] = Value::Array(strips);
            o
        })
        .collect();
    let trim: Vec<Value> = s
        .steps
        .iter()
        .map(|t| {
            let list = |v: &[f64]| v.iter().map(|x| number(*x)).collect::<Vec<_>>();
            json!({
                "alpha": number(t.alpha),
                "beta": number(t.beta),
                "wrot": list(&[t.wrot.x, t.wrot.y, t.wrot.z]),
                "deflections": list(&t.delcon),
                "step": list(&t.step),
                "residuals": list(&t.residuals),
                "largest_residual": number(t.largest_residual),
            })
        })
        .collect();
    let mut case = json!({
        "case": s.case,
        "title": s.title.trim(),
        "configuration": file.header.title,
        "axes": if axes.standard_axes { "standard" } else { "geometry" },
        "reference": {
            "Sref": number(refs.sref),
            "Cref": number(refs.cref),
            "Bref": number(refs.bref),
            "xyz": p.xyz_ref.iter().map(|x| number(*x)).collect::<Vec<_>>(),
        },
        "counts": {
            "surfaces": mesh.surfaces.len(),
            "strips": mesh.strips.len(),
            "vortices": mesh.vortices.len(),
        },
        "state": state_of(&v),
        "controls": controls_of(file, &p.delcon),
        "designs": designs,
        "totals": totals_of(&v),
        "surfaces": surfaces,
        "trim": trim,
        // T940: VOLAR's own solver warnings (T995), as text.
        "warnings": s
            .solution
            .warnings
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>(),
    });
    // T2854: the bodies' loading (BDFORC's DCPB), which AVL's geometry plot
    // draws as arrows.
    if s.elements && !mesh.bodies.is_empty() {
        case["bodies"] = mesh
            .bodies
            .iter()
            .zip(&s.solution.bodies)
            .map(|(b, f)| {
                let dcp: Vec<Value> = f
                    .dcp
                    .iter()
                    .map(|d| json!([number(d.x), number(d.y), number(d.z)]))
                    .collect();
                json!({"name": b.name.trim_end(), "dcp": dcp})
            })
            .collect();
    }
    case
}

/// What `--elements` adds to each strip (T1690, T2655): always `dcp` and
/// `x_c`, and the values asked for by name.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Elements {
    /// `dcp` by name (or `--elements` alone): the text command then prints
    /// AVL's FE listing.
    pub dcp: bool,
    /// `gamma`: each vortex's circulation.
    pub gamma: bool,
    /// `force`: each vortex's force.
    pub force: bool,
    /// `normalwash`: the flow through each control point by its source.
    pub normalwash: bool,
    /// `pressure`: the pressure on both sides of each vortex's panel (T3647),
    /// for [`add_pressures_json`].
    pub pressure: bool,
}

impl Elements {
    /// `--elements`' value: `dcp` (what it always gives), `gamma`, `force`,
    /// `normalwash` and `pressure`, separated by commas.
    ///
    /// # Errors
    /// The message for any other name.
    pub fn parse(text: &str) -> Result<Self, String> {
        let mut e = Self::default();
        for name in text.split(',').map(str::trim) {
            match name {
                "dcp" => e.dcp = true,
                "gamma" => e.gamma = true,
                "force" => e.force = true,
                "normalwash" => e.normalwash = true,
                "pressure" => e.pressure = true,
                _ => {
                    return Err(format!(
                        "`{name}` is not one of dcp, gamma, force, normalwash, pressure"
                    ));
                }
            }
        }
        Ok(e)
    }

    /// Whether it asks for what [`add_elements_json`] adds.
    #[must_use]
    pub fn adds(self) -> bool {
        self.gamma || self.force || self.normalwash
    }

    /// Whether it asks for what only the JSON gives.
    #[must_use]
    pub fn needs_json(self) -> bool {
        self.gamma || self.force || self.pressure
    }
}

/// `--convergence`'s object of a case (T1601): for `CL` and `CDind` the
/// value on the file's mesh, at twice its vortex counts and extrapolated, and
/// the file's mesh's error.
#[must_use]
pub fn convergence_json(c: &volar_aero::convergence::Convergence) -> Value {
    json!({"CL": estimate_json(c.cl), "CDind": estimate_json(c.cdi)})
}

/// A Richardson estimate: its `mesh`, `twice` and `extrapolated` values, and
/// the file's mesh's `error`.
#[must_use]
pub fn estimate_json(e: volar_aero::convergence::Estimate) -> Value {
    json!({
        "mesh": number(e.coarse),
        "twice": number(e.fine),
        "extrapolated": number(e.extrapolated),
        "error": number(e.coarse_error()),
    })
}

/// Calls `f` with each strip's object of `case`, an object of
/// [`solve_json`], and its row of `rows`, which are in the mesh's strip
/// order; a strip past the rows' end is left as it is.
pub(crate) fn for_each_strip<T>(case: &mut Value, rows: &[T], mut f: impl FnMut(&mut Value, &T)) {
    let strips = case["surfaces"]
        .as_array_mut()
        .into_iter()
        .flatten()
        .filter_map(|s| s["strips"].as_array_mut())
        .flatten();
    for strip in strips {
        let row = strip["number"]
            .as_u64()
            .and_then(|n| rows.get(usize::try_from(n).ok()?.checked_sub(1)?));
        if let Some(row) = row {
            f(strip, row);
        }
    }
}

/// Adds each strip's `pressure` (T3647) to [`solve_json`]'s object: the
/// pressure coefficients on the `lower` and the `upper` side of its vortices'
/// panels, front to back, those of `volar pressures` for the loads `dcp`.
/// `null` on every strip of a model that has none
/// ([`crate::survey::no_pressures`]).
pub fn add_pressures_json(value: &mut Value, mesh: &Mesh, dcp: &[f64]) {
    let mut cp = vec![[f64::NAN; 2]; mesh.vortices.len()];
    let surfaces = volar_aero::oml::oml_surfaces(mesh, dcp).ok();
    for s in surfaces.iter().flatten() {
        for (&[_, vortex], e) in s.ids.iter().zip(&s.elements) {
            cp[vortex] = [e[6], e[7]];
        }
    }
    for_each_strip(value, &mesh.strips, |strip, st| {
        let own = &cp[st.first_vortex..st.first_vortex + st.n_vortices];
        let side = |k: usize| -> Value { own.iter().map(|c| number(c[k])).collect() };
        strip["pressure"] = match surfaces {
            Some(_) => json!({"lower": side(0), "upper": side(1)}),
            None => Value::Null,
        };
    });
}

/// Adds each strip's `gamma` (its vortices' circulations over the flight
/// speed, front to back, in the geometry's length unit) and `force` (their
/// forces `[x, y, z]` per unit dynamic pressure, geometry axes) and
/// `normalwash` (the flow through its control points by source, T3237) to
/// [`solve_json`]'s object, as `wanted` names them, from `prep`, a setup
/// that serves `point`, whose `solution` is. With `normalwash` the case also
/// gets `downwash`, the sources' averages ([`crate::downwash::json`]).
///
/// # Errors
/// [`volar_aero::exec::SolveError`] as [`volar_aero::Prepared::vortex_forces`].
pub fn add_elements_json(
    value: &mut Value,
    wanted: Elements,
    mesh: &Mesh,
    prep: &volar_aero::Prepared,
    (point, solution): (&OperatingPoint, &Solution),
    deldes: &[f64],
) -> Result<(), volar_aero::exec::SolveError> {
    let gamma = wanted
        .gamma
        .then(|| prep.circulations(mesh, point, deldes))
        .transpose()?;
    let force = wanted
        .force
        .then(|| prep.vortex_forces(mesh, point, deldes))
        .transpose()?;
    let wash = wanted
        .normalwash
        .then(|| prep.normalwash_parts(mesh, point, deldes))
        .transpose()?;
    if let Some(w) = &wash {
        let dir = volar_aero::AxisOptions::default().dir();
        let blocks = volar_aero::outsurf::strip_force_blocks(mesh, solution, point.xyz_ref, dir);
        let sources = crate::downwash::sources(mesh, &blocks, w);
        value["downwash"] = crate::downwash::json(sources.as_deref());
    }
    let surfaces = value["surfaces"].as_array_mut().into_iter().flatten();
    for strip in surfaces.flat_map(|s| s["strips"].as_array_mut().into_iter().flatten()) {
        let number_of = strip["number"]
            .as_u64()
            .and_then(|n| usize::try_from(n).ok());
        let Some(st) = number_of.and_then(|n| mesh.strips.get(n - 1)) else {
            continue;
        };
        let range = st.first_vortex..st.first_vortex + st.n_vortices;
        if let Some(g) = &gamma {
            strip["gamma"] = g[range.clone()].iter().map(|x| number(*x)).collect();
        }
        if let Some(f) = &force {
            strip["force"] = f[range.clone()]
                .iter()
                .map(|f| json!([number(f.force.x), number(f.force.y), number(f.force.z)]))
                .collect();
        }
        if let Some(w) = &wash {
            let list =
                |v: &[f64]| -> Value { v[range.clone()].iter().map(|x| number(*x)).collect() };
            strip["normalwash"] = json!({
                "surfaces": w.surfaces.iter().map(|s| list(s)).collect::<Vec<_>>(),
                "bodies": list(&w.bodies),
                "onset": list(&w.onset),
                "controls": list(&w.controls),
            });
        }
    }
    Ok(())
}
