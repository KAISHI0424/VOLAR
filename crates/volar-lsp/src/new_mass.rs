//! T3871: the `NAME.mass` that "New Mass File" starts beside a model without
//! one: units, gravity, air density and one line for the whole airplane, with
//! what each number means. A model's first run case may have a mass already
//! (AVL writes them there); its numbers are taken over, so that the new file
//! changes no force (only the eigenmodes, by the air's apparent mass, which AVL
//! leaves out without a mass file). Otherwise they are made up from the model's size, and
//! the file says so.

use std::path::Path;

use serde_json::{Value, json};
use volar_io::avl::{AvlFile, parse_avl};
use volar_io::case::companion_path;
use volar_io::run::names::RunNames;
use volar_io::run::tables::Parameter;
use volar_io::text::{csv_number, six_digits};

/// The request of "New Mass File".
pub const METHOD: &str = "volar/massFile";

/// The length units a model may be in, as the editor offers them: the name,
/// and its size in metres.
pub const LENGTHS: [(&str, f64); 5] = [
    ("m", 1.0),
    ("ft", 0.3048),
    ("in", 0.0254),
    ("cm", 0.01),
    ("mm", 0.001),
];

/// The numbers of the new file.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Whole {
    /// The model's length unit in metres.
    pub length: f64,
    pub mass: f64,
    pub cg: [f64; 3],
    /// `Ixx Iyy Izz Ixy Ixz Iyz`, about the CG, in kg and squares of the
    /// model's length unit.
    pub inertia: [f64; 6],
    pub gravity: f64,
    pub density: f64,
}

/// `x` rounded to two digits: more would look like a measured number.
fn two_digits(x: f64) -> f64 {
    format!("{x:.1e}").parse().unwrap_or(x)
}

/// Numbers of an airplane of the model's size, whose lengths are in units of
/// `unit` metres: ten kg for a square metre of wing, a mass that grows with the size's cube, as real
/// airplanes' do on the whole, and the inertias of a flat body whose radii of
/// gyration are a quarter of the half span and 0.38 of the half length.
pub fn made_up(avl: &AvlFile, unit: f64) -> Whole {
    let size = |x: f64| {
        if x.is_finite() && x > 0.0 { x } else { 1.0 }
    };
    let h = &avl.header;
    let (area, span) = (size(h.sref), size(h.bref));
    let (mut from, mut to) = (f64::INFINITY, f64::NEG_INFINITY);
    for s in &avl.surfaces {
        for section in &s.sections {
            let x = section.xle[0] * s.scale[0] + s.translate[0];
            from = from.min(x);
            to = to.max(x + section.chord * s.scale[0]);
        }
    }
    let length = size(to - from);
    let mass = two_digits(10.0 * area * area.sqrt() * unit * unit * unit);
    let about = |radius: f64| two_digits(mass * radius * radius);
    let (ixx, iyy) = (about(0.25 * span / 2.0), about(0.38 * length / 2.0));
    Whole {
        length: unit,
        mass,
        cg: h.xyz_ref.map(six_digits),
        inertia: [ixx, iyy, two_digits(ixx + iyy), 0.0, 0.0, 0.0],
        gravity: 9.80665,
        density: 1.225,
    }
}

/// The numbers of the first run case of the `.run` file `text`, if it has a
/// mass and inertias that are more than the 1 AVL writes without a mass file.
pub fn of_run(avl: &AvlFile, text: &str) -> Option<Whole> {
    use volar_io::run::read::{RunTables, read_run_bytes};
    let controls = avl.control_name_bytes();
    let mut tables = RunTables::zeroed(controls.len());
    let report = read_run_bytes(text.as_bytes(), &RunNames::new(&controls), &mut tables);
    if report.error.is_some() || tables.nrun == 0 {
        return None;
    }
    let of = |p: Parameter| tables.parval[0][p as usize];
    let four = [
        Parameter::Mass,
        Parameter::Ixx,
        Parameter::Iyy,
        Parameter::Izz,
    ]
    .map(of);
    let two = [Parameter::Gravity, Parameter::Density].map(of);
    let real = |x: &f64| x.is_finite() && *x > 0.0;
    if !four.iter().chain(&two).all(real) || four.iter().all(|&x| x == 1.0) {
        return None;
    }
    Some(Whole {
        // AVL's own, without a mass file.
        length: 1.0,
        mass: four[0],
        cg: [Parameter::XCg, Parameter::YCg, Parameter::ZCg].map(of),
        inertia: [
            four[1],
            four[2],
            four[3],
            // A run case has the inertia tensor's elements, a mass file the
            // products of inertia: the other sign.
            -of(Parameter::Ixy),
            -of(Parameter::Izx),
            -of(Parameter::Iyz),
        ],
        gravity: two[0],
        density: two[1],
    })
}

/// The text of the new file for the model named `model`; `run` is the name of
/// the run file the numbers of `w` are from, `None` for made up ones.
pub fn start_text(model: &str, w: &Whole, run: Option<&str>) -> String {
    let source = match run {
        Some(run) => format!(
            "# The numbers are those of the first run case of {run}: the forces stay as they are, and\n\
             # the eigenmodes get the air's apparent mass, which AVL adds with any mass file."
        ),
        None => {
            "# The mass and the inertias are MADE UP from the model's size: put in your own.".into()
        }
    };
    let line: Vec<String> = [w.mass]
        .iter()
        .chain(&w.cg)
        .chain(&w.inertia)
        // Never -0. AVL ignores what stands after column 128.
        .map(|x| format!("{:>9}", csv_number(x + 0.0)))
        .collect();
    let (l, g, rho) = (w.length, w.gravity, w.density);
    format!(
        "\
# The mass, CG and inertias of {model}, for its trims and eigenmodes.
{source}

# One unit of {model}'s lengths in metres (0.3048 for feet, 0.0254 for inches),
# and one unit of the masses below in kilograms (0.001 for grams).
Lunit = {l} m
Munit = 1 kg
Tunit = 1 s

# Gravity and the air's density, in the units named above.
g   = {g}
rho = {rho}

# A line for each part, or one for the whole airplane: its mass, its own CG
# (x aft, y to the right, z up, from the .avl file's origin, in its lengths),
# and its moments and products of inertia about that CG (Munit times Lunit^2).
#   mass         x         y         z       Ixx       Iyy       Izz       Ixy       Ixz       Iyz
{}  ! whole airplane
",
        line.join(" ")
    )
}

/// The `volar/massFile` answer for the model at `model` with the editor's
/// `text`, the text of the run file beside it, and the model's length unit (a
/// name of [`LENGTHS`], for made up numbers only; any other is a metre): `{"file", "path", "text",
/// "run"}`, `text` null when the file is there already and `run` the run file
/// the numbers are from, null for made up ones; or `{"error"}` for a model
/// that can't be read.
pub fn mass_file(model: &Path, text: &str, run_text: Option<&str>, unit: &str) -> Value {
    let path = companion_path(model, "mass");
    let name = |p: &Path| {
        let name = p.file_name().unwrap_or_default();
        name.to_string_lossy().into_owned()
    };
    let there = std::fs::symlink_metadata(&path).is_ok();
    let (mut start, mut from) = (None, None);
    if !there {
        let avl = match parse_avl(text) {
            Ok(avl) => avl,
            Err(e) => return json!({"error": format!("{} can't be read: {e}", name(model))}),
        };
        let taken = run_text.and_then(|t| of_run(&avl, t));
        from = taken.map(|_| name(&companion_path(model, "run")));
        let unit = LENGTHS.iter().find(|u| u.0 == unit).map_or(1.0, |u| u.1);
        let whole = taken.unwrap_or_else(|| made_up(&avl, unit));
        start = Some(start_text(&name(model), &whole, from.as_deref()));
    }
    json!({"file": name(&path), "path": path.to_string_lossy(), "text": start, "run": from})
}
