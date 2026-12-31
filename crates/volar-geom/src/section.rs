//! One type for a section's airfoil, whatever the `.avl` file gave: AVL's
//! default flat section, a NACA 4-digit section ([`crate::naca::naca4`]) or
//! an airfoil outline from `AFILE` or `AIRFOIL`
//! ([`crate::airfoil::section_airfoil`]).
//!
//! AVL keeps all three in the same arrays (`XASEC`, `SASEC`, `TASEC` and the
//! `XLASEC`/`ZLASEC`/`XUASEC`/`ZUASEC` outline for CPOML); so does
//! [`SectionShape`]. VOLAR keeps the thickness and outline (AVL's lattice only
//! needs the slope) for the STL export later.

use crate::airfoil::SectionAirfoil;
use crate::interp::akima;
use crate::naca::NacaSection;
use volar_math::Portable;

/// Where a [`SectionShape`] came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SectionKind {
    /// No airfoil given: AVL's flat plate.
    Flat,
    /// The `NACA` keyword.
    Naca,
    /// The `AFILE` or `AIRFOIL` keyword.
    Airfoil,
}

/// A section's airfoil, sampled at stations along its chord as AVL samples it.
/// Every field has one value per station.
#[derive(Debug, Clone, PartialEq)]
pub struct SectionShape {
    /// Where the shape came from.
    pub kind: SectionKind,
    /// `XASEC`: the stations as chord fractions, 0 to 1.
    pub x: Vec<f64>,
    /// `SASEC`: camber-line slope dz/dx at each station.
    pub slope: Vec<f64>,
    /// `TASEC`: thickness at each station, as a fraction of chord.
    pub thickness: Vec<f64>,
    /// `XLASEC`: lower-surface x (before the stations were rescaled).
    pub x_lower: Vec<f64>,
    /// `ZLASEC`: lower-surface z.
    pub z_lower: Vec<f64>,
    /// `XUASEC`: upper-surface x (before the stations were rescaled).
    pub x_upper: Vec<f64>,
    /// `ZUASEC`: upper-surface z.
    pub z_upper: Vec<f64>,
}

impl SectionShape {
    /// AVL's default section, set at every `SECTION` before any `NACA`,
    /// `AIRFOIL` or `AFILE`: a flat camber line at 2 stations, x = 0 and 1,
    /// with zero slope and thickness. AVL's outline points are all 0, x
    /// included; this keeps them so.
    // Ported from AVL 3.52 ainput.f: INPUT (keyword SECTION, default section)
    pub fn flat() -> Self {
        SectionShape {
            kind: SectionKind::Flat,
            x: vec![0.0, 1.0],
            slope: vec![0.0, 0.0],
            thickness: vec![0.0, 0.0],
            x_lower: vec![0.0, 0.0],
            z_lower: vec![0.0, 0.0],
            x_upper: vec![0.0, 0.0],
            z_upper: vec![0.0, 0.0],
        }
    }

    /// Number of stations (AVL's `NASEC`).
    pub fn stations(&self) -> usize {
        self.x.len()
    }
}

impl From<NacaSection> for SectionShape {
    fn from(s: NacaSection) -> Self {
        SectionShape {
            kind: SectionKind::Naca,
            x: s.x,
            slope: s.slope,
            thickness: s.thickness,
            x_lower: s.x_lower,
            z_lower: s.z_lower,
            x_upper: s.x_upper,
            z_upper: s.z_upper,
        }
    }
}

/// The shape only: [`SectionAirfoil::le_found`] and
/// [`SectionAirfoil::failed_inversions`] are for warnings and are dropped.
impl From<SectionAirfoil> for SectionShape {
    fn from(s: SectionAirfoil) -> Self {
        SectionShape {
            kind: SectionKind::Airfoil,
            x: s.x,
            slope: s.slope,
            thickness: s.thickness,
            x_lower: s.x_lower,
            z_lower: s.z_lower,
            x_upper: s.x_upper,
            z_upper: s.z_upper,
        }
    }
}

/// The camber slope at chord fraction `xc` of a strip between two sections,
/// as AVL's `MAKESURF` sets `SLOPEC` (at a control point) and `SLOPEV` (at a
/// vortex): each section's slope at `xc` from [`akima`] on its stations,
/// blended by the strip's span fraction `fc` (0 at `left`, 1 at `right`),
/// each weighted by its chord over the strip's chord:
///
/// `(1 - fc) (c_left / c) s_left + fc (c_right / c) s_right`
///
/// with `chords = [c_left, c_right, c]`. Weighting by chord blends the
/// camber *heights* linearly across the span, not the slopes.
// Ported from AVL 3.52 amake.f: MAKESURF (lines 517-528)
pub fn blended_slope(
    left: &SectionShape,
    right: &SectionShape,
    xc: f64,
    fc: f64,
    chords: [f64; 3],
) -> f64 {
    let (slopel, _) = akima(&left.x, &left.slope, xc);
    let (sloper, _) = akima(&right.x, &right.slope, xc);
    let [chordl, chordr, chordc] = chords;
    (1.0 - fc) * (chordl / chordc) * slopel + fc * (chordr / chordc) * sloper
}

impl SectionShape {
    /// AVL's zero-camber airfoil for an `AFILE` it can't read ("Airfoil
    /// file not found ... Using default zero-camber airfoil"): 50 equally
    /// spaced stations with zero slope, thickness and outline points.
    // Ported from AVL 3.52 ainput.f: INPUT (AFILE: IF(NBL.EQ.0) ... zero-camber airfoil)
    pub fn zero_camber() -> Self {
        let n = crate::airfoil::AIRFOIL_STATIONS;
        let zeros = vec![0.0; n];
        SectionShape {
            kind: SectionKind::Flat,
            x: (0..n).map(|i| i as f64 / (n - 1) as f64).collect(),
            slope: zeros.clone(),
            thickness: zeros.clone(),
            x_lower: zeros.clone(),
            z_lower: zeros.clone(),
            x_upper: zeros.clone(),
            z_upper: zeros,
        }
    }
}

/// The highest point of a sampled curve as `[x, value]`: the top of the
/// parabola through the highest sample and its neighbours, or the sample
/// itself at an end or where they make no parabola.
fn peak(x: &[f64], y: impl Fn(usize) -> f64) -> [f64; 2] {
    let Some(k) = (0..x.len()).max_by(|&a, &b| y(a).total_cmp(&y(b)).then(b.cmp(&a))) else {
        return [0.0, 0.0];
    };
    let top = [x[k], y(k)];
    if k == 0 || k + 1 == x.len() {
        return top;
    }
    let (a, b) = (x[k - 1] - x[k], x[k + 1] - x[k]);
    let (ya, yb) = (y(k - 1) - y(k), y(k + 1) - y(k));
    // y = p d^2 + q d about the highest sample.
    let p = (ya / a - yb / b) / (a - b);
    let q = ya / a - p * a;
    let d = -q / (2.0 * p);
    if p < 0.0 && d > a && d < b {
        [x[k] + d, y(k) - q * q / (4.0 * p)]
    } else {
        top
    }
}

impl SectionShape {
    /// The largest thickness, a fraction of the chord, and where it is, as
    /// `[x, thickness]` (T2582), from the parabola through the stations
    /// round it. `None` for a section without thickness.
    pub fn largest_thickness(&self) -> Option<[f64; 2]> {
        (!self.has_no_thickness()).then(|| peak(&self.x, |i| self.thickness[i]))
    }

    /// The largest camber, a fraction of the chord, and where it is, as
    /// `[x, camber]` (T2582): the height of the middle of the surface
    /// points over the straight line between its ends, below 0 when it is
    /// largest downward. `None` without camber (within
    /// [`crate::outline::THICKNESS_TOLERANCE`]).
    pub fn largest_camber(&self) -> Option<[f64; 2]> {
        let mid = |i: usize| 0.5 * (self.z_upper[i] + self.z_lower[i]);
        let last = self.stations().checked_sub(1)?;
        let line = |i: usize| (1.0 - self.x[i]) * mid(0) + self.x[i] * mid(last);
        let up = peak(&self.x, |i| mid(i) - line(i));
        let [x, down] = peak(&self.x, |i| line(i) - mid(i));
        let [x, camber] = if down > up[1] { [x, -down] } else { up };
        (camber.abs() > crate::outline::THICKNESS_TOLERANCE).then_some([x, camber])
    }

    /// The largest thickness and camber in words (T2582), such as
    /// "thickness 12.00 % at 30 % of the chord, no camber"; "flat" for a
    /// section with neither.
    pub fn size_words(&self) -> String {
        let (t, c) = (self.largest_thickness(), self.largest_camber());
        if t.is_none() && c.is_none() {
            return "flat".to_string();
        }
        let size = |what: &str, p: Option<[f64; 2]>| match p {
            Some([x, v]) => format!(
                "{what} {:.2} % at {:.0} % of the chord",
                100.0 * v,
                100.0 * x
            ),
            None => format!("no {what}"),
        };
        format!("{}, {}", size("thickness", t), size("camber", c))
    }

    /// Whether the section has no thickness at any station (within
    /// [`crate::outline::THICKNESS_TOLERANCE`] of 0).
    pub fn has_no_thickness(&self) -> bool {
        self.thickness
            .iter()
            .all(|t| t.abs() <= crate::outline::THICKNESS_TOLERANCE)
    }

    /// A section with no thickness (every station within
    /// [`crate::outline::THICKNESS_TOLERANCE`] of 0) given the thickness of
    /// a NACA 4-digit section, `fraction` of the chord at its thickest
    /// (task T2552). AVL's flat section becomes [`crate::naca::naca_symmetric`];
    /// a section with a camber line keeps its stations, slopes and camber
    /// line, with half the thickness set off on each side normal to it, as
    /// NACA sections are built (`NACA 2400` becomes `NACA 2412` with 0.12).
    /// A section that has a thickness is returned as it is.
    ///
    /// This is VOLAR's own: AVL's lattice does not use the thickness.
    pub fn with_flat_thickness(&self, fraction: f64) -> SectionShape {
        if !self.has_no_thickness() {
            return self.clone();
        }
        if self.kind == SectionKind::Flat {
            return SectionShape {
                kind: SectionKind::Flat,
                ..crate::naca::naca_symmetric(fraction).into()
            };
        }
        let mut out = self.clone();
        for i in 0..self.stations() {
            let thk = crate::naca::thickness_at(fraction, self.x[i]);
            let th = self.slope[i].patan();
            let xc = 0.5 * (self.x_upper[i] + self.x_lower[i]);
            let zc = 0.5 * (self.z_upper[i] + self.z_lower[i]);
            out.thickness[i] = thk;
            out.x_lower[i] = xc + 0.5 * thk * th.psin();
            out.x_upper[i] = xc - 0.5 * thk * th.psin();
            out.z_lower[i] = zc - 0.5 * thk * th.pcos();
            out.z_upper[i] = zc + 0.5 * thk * th.pcos();
        }
        out
    }
}

/// The shape AVL builds for `section` of a file in folder `dir`: its last
/// `NACA`, `AIRFOIL` or `AFILE` (with its x/c range), or AVL's flat section
/// without one. An `AFILE` that can't be read, or has no points, gives
/// [`SectionShape::zero_camber`], as in AVL.
///
/// # Errors
/// Why AVL does not take the section's outline, in the loader's words without
/// its place in the file: a shape on which AVL stops, or one it hangs on
/// (files [`crate::input::load_avl_bytes`] refuses).
///
/// The surface points are AVL's too, with its wrong nose on a cambered NACA
/// section; [`solid_shape`] has the real one.
// Ported from AVL 3.52 ainput.f: INPUT (SECTION defaults; keywords NACA, AIRFOIL, AFILE)
pub fn section_shape(
    section: &volar_io::avl::Section,
    dir: &std::path::Path,
) -> Result<SectionShape, String> {
    use volar_io::avl::Airfoil;
    let Some(spec) = &section.airfoil else {
        return Ok(SectionShape::flat());
    };
    let range = spec.x_range_used();
    match &spec.shape {
        Airfoil::Naca(d) => Ok(crate::naca::naca4(*d, range).into()),
        Airfoil::Coordinates(p) => points_shape(p, range),
        Airfoil::File(name) => {
            file_shape(&dir.join(name), range).unwrap_or_else(|| Ok(SectionShape::zero_camber()))
        }
    }
}

/// The shape of an airfoil's points between the chord fractions `range`, or
/// why AVL does not take them, in the loader's words
/// ([`crate::input::check_shape`]): a shape on which AVL stops (T1311), or
/// one it hangs on, which comes out as numbers that aren't (T3110).
fn points_shape(p: &[[f64; 2]], range: [f64; 2]) -> Result<SectionShape, String> {
    use volar_io::avl::{ShapeKind, ShapePoints};
    let (x, y): (Vec<f64>, Vec<f64>) = p.iter().map(|q| (q[0], q[1])).unzip();
    let shape = crate::airfoil::section_airfoil(&x, &y, range).map(SectionShape::from);
    let numbers = |s: &SectionShape| !s.slope.iter().chain(&s.thickness).any(|v| v.is_nan());
    if !shape.as_ref().is_ok_and(numbers) {
        crate::input::check_shape(&ShapePoints {
            kind: ShapeKind::Airfoil,
            line: 0,
            points: p,
            x_range: Some(range),
        })
        .map_err(|e| e.message)?;
    }
    shape.map_err(|e| e.to_string())
}

/// The shape of the airfoil file at `path` between the chord fractions
/// `range`; `None` when it can't be read or has no points.
///
/// # Errors
/// As [`section_shape`].
pub fn file_shape(path: &std::path::Path, range: [f64; 2]) -> Option<Result<SectionShape, String>> {
    file_points(path).map(|p| points_shape(&p, range))
}

/// The points of the airfoil file at `path`; `None` when it can't be read or
/// has none.
fn file_points(path: &std::path::Path) -> Option<Vec<[f64; 2]>> {
    volar_io::text::read_text(path)
        .ok()
        .and_then(|t| volar_io::coords::read_coordinates(&t).ok())
        .map(|c| c.points)
        .filter(|p| !p.is_empty())
}

/// The shape of `section` for the solids VOLAR exports: [`section_shape`],
/// but a `NACA` section has the published camber line
/// ([`crate::naca::naca4_published`]), not AVL's height (task T2571).
/// Everything else, and a NACA section without camber, is the same.
///
/// # Errors
/// As [`section_shape`].
pub fn solid_shape(
    section: &volar_io::avl::Section,
    dir: &std::path::Path,
) -> Result<SectionShape, String> {
    if let Some(spec) = &section.airfoil
        && let volar_io::avl::Airfoil::Naca(d) = spec.shape
    {
        return Ok(crate::naca::naca4_published(d, spec.x_range_used()).into());
    }
    section_shape(section, dir)
}

/// The short name of an airfoil, for a label (T3206): "NACA 2412", the name
/// of its file without the folders, or "AIRFOIL points".
pub fn airfoil_name(airfoil: &volar_io::avl::Airfoil) -> String {
    use volar_io::avl::Airfoil;
    match airfoil {
        Airfoil::Naca(d) => format!("NACA {d:04}"),
        Airfoil::Coordinates(_) => "AIRFOIL points".to_string(),
        Airfoil::File(name) => {
            let last = name.trim().rsplit(['/', '\\']).next();
            last.unwrap_or_default().to_string()
        }
    }
}

/// The airfoil of `section`, whose shape is `shape`, in words (T2582):
/// where it comes from, the part of it that is used and
/// [`SectionShape::size_words`], such as "NACA 2412: thickness 12.00 % at
/// 30 % of the chord, camber 2.00 % at 40 % of the chord"; "no airfoil: flat"
/// for a section without one.
pub fn airfoil_words(section: &volar_io::avl::Section, shape: &SectionShape) -> String {
    use volar_io::avl::Airfoil;
    let size = shape.size_words();
    let Some(spec) = &section.airfoil else {
        return format!("no airfoil: {size}");
    };
    let source = match &spec.shape {
        Airfoil::File(name) => format!("AFILE {name}"),
        shape => airfoil_name(shape),
    };
    match spec.x_range_used() {
        [0.0, 1.0] => format!("{source}: {size}"),
        [from, to] => format!("{source} from x/c {from} to {to}: {size}"),
    }
}
