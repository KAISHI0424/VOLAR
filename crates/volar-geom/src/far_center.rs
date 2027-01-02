//! T3938: a center of gravity far outside the airplane, as one in inches
//! beside a model in feet. AVL trims about any place and finds the modes of it.

use volar_io::avl::AvlFile;
use volar_io::run::names::RunNames;
use volar_io::run::read::{RunGetReport, RunTables, case_headers, listed, parameters_given};
use volar_io::run::tables::Parameter;
use volar_io::text::six_digits;

/// The smallest and the largest x, y and z of the surfaces' sections, leading
/// and trailing edges (without their incidence), scaled and translated, with
/// the images of `YDUPLICATE` and, without one, of AVL's own plane of symmetry
/// in y. `None` without a section or with a number that is not finite.
#[must_use]
pub fn surfaces_box(file: &AvlFile) -> Option<[[f64; 2]; 3]> {
    let half = (file.header.iysym != 0).then_some(0.0);
    let mut out = [[f64::INFINITY, f64::NEG_INFINITY]; 3];
    let mut finite = true;
    for s in &file.surfaces {
        for c in &s.sections {
            let [x, y, z] = [0, 1, 2].map(|k| s.scale[k] * c.xle[k] + s.translate[k]);
            let image = s.y_duplicate.or(half).map_or(y, |plane| 2.0 * plane - y);
            for at in [[x, y, z], [x + s.scale[0] * c.chord, image, z]] {
                finite &= at.iter().all(|v| v.is_finite());
                take(&mut out, at);
            }
        }
    }
    let sections = file.surfaces.iter().any(|s| !s.sections.is_empty());
    (finite && sections).then_some(out)
}

/// Widens a box so that the point `at` is in it.
pub(crate) fn take(sides: &mut [[f64; 2]; 3], at: [f64; 3]) {
    for ([low, high], v) in sides.iter_mut().zip(at) {
        (*low, *high) = (low.min(v), high.max(v));
    }
}

/// [`surfaces_box`] with the file's reference point: bodies can reach past the
/// surfaces, and a tail alone may fly about the center of its airplane.
#[must_use]
pub fn airplane_box(file: &AvlFile) -> Option<[[f64; 2]; 3]> {
    let point = file.header.xyz_ref;
    let mut out = surfaces_box(file)?;
    take(&mut out, point);
    point.iter().all(|x| x.is_finite()).then_some(out)
}

/// Which of the coordinates in `place` (x, y, z in the `.avl` file's unit;
/// `None` for one that is not given), each with its name and its unit's text,
/// lies farther outside the airplane ([`airplane_box`]) than this is long in
/// its longest direction, or than `Bref` or `Cref` is: `X_cg 450 is far outside
/// the airplane, which lies between x = 0 and 38.5: is it in other units than
/// the .avl file's?`; `None` for a center near the airplane.
#[must_use]
pub fn far_center(file: &AvlFile, place: [Option<(&str, f64, &str)>; 3]) -> Option<String> {
    let around = airplane_box(file)?;
    let reference = file.header.bref_used().max(file.header.cref_used());
    let sizes = around.iter().map(|[low, high]| high - low);
    let longest = sizes.fold(reference, f64::max);
    let mut far = Vec::new();
    for ((axis, [low, high]), given) in ["x", "y", "z"].into_iter().zip(around).zip(place) {
        let Some((name, value, unit)) = given else {
            continue;
        };
        if value.is_finite() && (low - value).max(value - high) > longest {
            let at = format!("{name} {}{unit}", six_digits(value));
            let (low, high) = (six_digits(low), six_digits(high));
            far.push((at, format!("{axis} = {low} and {high}")));
        }
    }
    let (one, which) = match far.len() {
        0 => return None,
        1 => ("is", "is it"),
        _ => ("are", "are they"),
    };
    Some(format!(
        "{} {one} far outside the airplane, which lies between {}: {which} in other units than the \
         .avl file's?",
        listed(far.iter().map(|(at, _)| at.clone())),
        listed(far.iter().map(|(_, lie)| lie.clone())),
    ))
}

/// [`far_center`] of a `.mass` file's center of gravity, in its `Lunit` as
/// AVL's `MSET` writes it into a run case; `None` also for one without masses.
#[must_use]
pub fn far_mass_center(file: &AvlFile, mass: &volar_io::mass::MassFile) -> Option<String> {
    let cg = mass.properties()?.cg.map(|x| x / mass.length_unit.value);
    let names = ["C.G. x", "C.G. y", "C.G. z"];
    far_center(file, [0, 1, 2].map(|k| Some((names[k], cg[k], " Lunit"))))
}

/// A run case whose center of gravity lies far outside the airplane.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FarCase {
    /// The line of the run case's (first) header, from 1.
    pub line: usize,
    /// The run case, from 1.
    pub case: usize,
    /// `run case 1: ` and [`far_center`]'s words.
    pub message: String,
}

impl FarCase {
    /// Those of the `.run` file `bytes` beside `file`, in the order of their
    /// headers; `report` and `tables` are `read_run_bytes`' for the same bytes
    /// and `names`. A coordinate without a line, where AVL takes 0, is
    /// [`volar_io::run::read::LeftOut`]'s matter, and one of `replaced`, which
    /// a command's option gives, the option's.
    #[must_use]
    pub fn all(
        file: &AvlFile,
        bytes: &[u8],
        names: &RunNames,
        report: &RunGetReport,
        tables: &RunTables,
        replaced: &[Parameter],
    ) -> Vec<Self> {
        if report.error.is_some() {
            return Vec::new();
        }
        let given = parameters_given(bytes, names, report, tables.nrun);
        let mut out: Vec<Self> = Vec::new();
        let mut seen = Vec::new();
        for (case, line) in case_headers(bytes, report.latin1) {
            if seen.contains(&case) {
                continue;
            }
            seen.push(case);
            let place = [
                (Parameter::XCg, "X_cg"),
                (Parameter::YCg, "Y_cg"),
                (Parameter::ZCg, "Z_cg"),
            ]
            .map(|(p, name)| {
                let has = given[case - 1][p.index() - 1] && !replaced.contains(&p);
                has.then(|| (name, tables.parval[case - 1][p as usize], ""))
            });
            if let Some(far) = far_center(file, place) {
                out.push(Self {
                    line,
                    case,
                    message: format!("run case {case}: {far}"),
                });
            }
        }
        out
    }
}
