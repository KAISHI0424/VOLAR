//! Data model for the parts of an `.avl` file after the header.

use super::Header;
use crate::Warning;

impl AvlFile {
    /// Control variable names in the order AVL numbers them (first appearance).
    ///
    /// AVL 3.52 matches a name against a known one only when both have the
    /// same length (`NNAME .EQ. NDNAME`, with `NDNAME = INDEX(DNAME,' ') - 1`).
    /// A known name that fills all 16 bytes of `DNAME` has no blank, so
    /// its `NDNAME` is -1 and it never matches: every `CONTROL` line with a
    /// name of 16 or more bytes declares a new control variable
    /// ([`Control::matches`]). This keeps that behaviour so results match AVL.
    // Ported from AVL 3.52 ainput.f: INPUT (CONTROL keyword, DNAME lookup)
    pub fn control_names(&self) -> Vec<&str> {
        let mut known: Vec<&Control> = Vec::new();
        for c in self.sections().flat_map(|s| &s.controls) {
            if !known.iter().any(|k| k.matches(c)) {
                known.push(c);
            }
        }
        known.iter().map(|k| k.name.as_str()).collect()
    }

    /// [`AvlFile::control_names`] as the file's own bytes
    /// ([`Control::name_bytes`]), which AVL's `RUNGET` matches `.run` names
    /// against (T233).
    pub fn control_name_bytes(&self) -> Vec<&[u8]> {
        let mut known: Vec<&Control> = Vec::new();
        for c in self.sections().flat_map(|s| &s.controls) {
            if !known.iter().any(|k| k.matches(c)) {
                known.push(c);
            }
        }
        known.iter().map(|k| k.name_bytes.as_slice()).collect()
    }

    /// Design variable names in the order AVL numbers them.
    ///
    /// AVL 3.52 matches a new name against the *first n bytes* of each
    /// known name, where n is the new name's length, so `tw` after `twist` is
    /// the same variable ([`Design::find_in`]). This keeps that behaviour so
    /// results match AVL.
    // Ported from AVL 3.52 ainput.f: INPUT (DESIGN keyword, GNAME lookup)
    pub fn design_names(&self) -> Vec<&str> {
        let mut known: Vec<&Design> = Vec::new();
        for d in self.sections().flat_map(|s| &s.designs) {
            if d.find_in(&known).is_none() {
                known.push(d);
            }
        }
        known.iter().map(|k| k.name.as_str()).collect()
    }

    fn sections(&self) -> impl Iterator<Item = &Section> {
        self.surfaces.iter().flat_map(|s| &s.sections)
    }
}

/// A whole `.avl` file, as written (no geometry has been built yet).
#[derive(Debug, Clone, PartialEq)]
pub struct AvlFile {
    /// Title, Mach, symmetry and reference quantities.
    pub header: Header,
    /// Lifting surfaces, in file order.
    pub surfaces: Vec<Surface>,
    /// Slender bodies (fuselages, nacelles), in file order.
    pub bodies: Vec<Body>,
    /// Lines AVL would skip with a message (unknown or misplaced keywords).
    pub warnings: Vec<Warning>,
    /// Bodies AVL started (it printed their names) and then dropped because
    /// a `BFILE` could not be used, in file order (task T609). They are not
    /// in [`AvlFile::bodies`].
    pub dropped_bodies: Vec<DroppedBody>,
}

/// A body AVL dropped after reading its name (see
/// [`AvlFile::dropped_bodies`]).
#[derive(Debug, Clone, PartialEq)]
pub struct DroppedBody {
    /// The body's name, as [`Body::name`].
    pub name: String,
    /// File line of its `Nbody Bspace`, as [`Body::line`].
    pub line: usize,
}

/// A `SURFACE` block: one lifting surface made of sections.
#[derive(Debug, Clone, PartialEq)]
pub struct Surface {
    /// Surface name (line after `SURFACE`).
    pub name: String,
    /// File line of `Nchordwise Cspace [Nspanwise Sspace]` (1-based; 0 for a
    /// surface not read from a file).
    pub line: usize,
    /// File line of the `SURFACE` or `BODY` keyword that ends this surface
    /// (where AVL builds it with MAKESURF); `None` when the end of the file
    /// (or an `EOF` line) ends it, or for a surface not read from a file.
    pub closed_at: Option<usize>,
    /// `Nchordwise`: number of chordwise vortices.
    pub n_chord: i32,
    /// `Cspace`: chordwise spacing parameter.
    pub c_space: f64,
    /// `Nspanwise` and `Sspace`, if given for the whole surface
    /// (otherwise each section gives its own).
    pub span: Option<SpanSpacing>,
    /// `COMPONENT` (or `INDEX`) number; AVL uses the surface number when absent.
    pub component: Option<i32>,
    /// `YDUPLICATE` y-location of the mirror plane, if the surface is mirrored.
    pub y_duplicate: Option<f64>,
    /// `SCALE` factors for x, y, z (1 when absent).
    pub scale: [f64; 3],
    /// `TRANSLATE` offsets for x, y, z (0 when absent).
    pub translate: [f64; 3],
    /// `ANGLE` (or `AINC`): incidence added to every section, in degrees.
    pub angle_deg: f64,
    /// `false` after `NOWAKE`: the surface sheds no wake.
    pub wake: bool,
    /// `false` after `NOALBE`: freestream angles and rotations don't act on it.
    pub albe: bool,
    /// `false` after `NOLOAD`: its forces are left out of the totals.
    pub load: bool,
    /// AVL's `LRANGE` for the surface: `false` once a `NACA`, `AIRFOIL` or
    /// `AFILE` line with an active section asked for only part of an airfoil
    /// (see [`range_is_full`]). It stays `false` even when that airfoil is
    /// later replaced, or its file name has bad quotes, because AVL clears
    /// the flag as soon as it reads the keyword line. AVL uses it only for
    /// its surface-shape (CPOML) output.
    ///
    /// AVL's `BFILE` also clears `LRANGE(ISURF)` for a partial range, but a
    /// body is active only while `ISURF` is 0, so that writes `LRANGE(0)`,
    /// outside the array: in AVL's `SURF_L` common block that is
    /// `LFLOAD(NFMAX)`, the load flag of surface number `NFMAX`. VOLAR does
    /// not copy this; it matters only for a file with `NFMAX` surfaces.
    pub full_range: bool,
    /// `SECTION`s from root to tip (in file order).
    pub sections: Vec<Section>,
    /// `CDCL` given before the first section: the default polar of every section.
    pub cdcl: Option<CdCl>,
}

/// A `SECTION` of a surface: a chord line at one spanwise station.
#[derive(Debug, Clone, PartialEq)]
pub struct Section {
    /// File line of `Xle Yle Zle Chord Ainc [Nspan Sspace]` (1-based; 0 for a
    /// section not read from a file).
    pub line: usize,
    /// Leading-edge point `Xle Yle Zle`.
    pub xle: [f64; 3],
    /// `Chord` length.
    pub chord: f64,
    /// `Ainc` incidence angle in degrees.
    pub ainc_deg: f64,
    /// `Nspanwise Sspace` for the panel from this section to the next, if given.
    pub span: Option<SpanSpacing>,
    /// Airfoil from `NACA`, `AIRFOIL` or `AFILE`; a flat plate when absent.
    /// If several are given, the last one counts, as in AVL.
    pub airfoil: Option<AirfoilSpec>,
    /// `CLAF` lift-slope factor as written (see [`Section::claf_used`]).
    pub claf: Option<f64>,
    /// `CDCL` polar for this section (see [`Section::cdcl_used`]).
    pub cdcl: Option<CdCl>,
    /// `CONTROL` declarations: control surfaces hinged at this section.
    pub controls: Vec<Control>,
    /// `DESIGN` declarations: design variables acting on this section's incidence.
    pub designs: Vec<Design>,
}

/// A `CONTROL` line: `name gain Xhinge XYZhvec SgnDup`.
/// Missing values take AVL's defaults.
#[derive(Debug, Clone, PartialEq)]
pub struct Control {
    /// Control variable name (shared by every section that uses it).
    pub name: String,
    /// The name as written on the line (up to its first blank) in the bytes
    /// AVL reads: the UTF-8 bytes, or one byte per character of a file read
    /// as Latin-1. AVL keeps only 16 of them (`name`), but matches names on
    /// these bytes ([`Control::matches`]); a name cut inside a UTF-8
    /// character is shorter in `name` than in AVL.
    pub name_bytes: Vec<u8>,
    /// Deflection per unit control variable (default 1).
    pub gain: f64,
    /// Hinge position as a fraction of chord (default 0). Negative: control is
    /// ahead of the hinge (a leading-edge flap).
    pub x_hinge: f64,
    /// Hinge axis vector; all zeros (the default) means along the hinge line.
    pub hinge_axis: [f64; 3],
    /// Deflection sign on the `YDUPLICATE` mirror image (default 1, -1 for ailerons).
    pub sgn_dup: f64,
}

impl Control {
    /// Whether AVL takes `new`, on a later `CONTROL` line, for this control
    /// variable: AVL compares the name lengths first (`NNAME .EQ. NDNAME`,
    /// with `NDNAME = INDEX(DNAME,' ') - 1`, which is -1 for a full `DNAME`),
    /// so neither name may fill 16 bytes ([`super::VARIABLE_NAME_LENGTH`]), and then
    /// the names.
    // Ported from AVL 3.52 ainput.f: INPUT (CONTROL keyword, DNAME lookup)
    pub fn matches(&self, new: &Control) -> bool {
        let known = &self.name_bytes;
        let full = super::VARIABLE_NAME_LENGTH;
        known.len() < full && new.name_bytes == *known
    }
}

/// A `DESIGN` line: `name weight`.
#[derive(Debug, Clone, PartialEq)]
pub struct Design {
    /// Design variable name.
    pub name: String,
    /// The name as written on the line, in AVL's bytes (see
    /// [`Control::name_bytes`]).
    pub name_bytes: Vec<u8>,
    /// Incidence change per unit design variable (default 1).
    pub weight: f64,
}

impl Design {
    /// The slot (from 0) of the first of the `known` design variables that
    /// AVL takes this name for, if any.
    ///
    /// AVL compares the name's n bytes with the first n bytes of each known
    /// `GNAME(K)` (`LINE(1:NNAME) .EQ. GNAME(K)(1:NNAME)`), so a shorter name
    /// matches a longer known one that starts with it. `GNAME` holds 16
    /// bytes: a name longer than that is compared past the end of `GNAME(K)`,
    /// with the bytes AVL's memory holds there, the next slots (16 bytes
    /// each, blank-padded) and zero bytes after the last one used (AVL's
    /// arrays start zeroed). So two equal names of 17 bytes are two
    /// variables, but a third one matches the first, whose next slot now
    /// starts with the 17th byte.
    // Ported from AVL 3.52 ainput.f: INPUT (DESIGN keyword, GNAME lookup)
    pub fn find_in(&self, known: &[&Design]) -> Option<usize> {
        let len = super::VARIABLE_NAME_LENGTH;
        let mut memory: Vec<u8> = Vec::with_capacity(known.len() * len);
        for k in known {
            let kept = &k.name_bytes[..k.name_bytes.len().min(len)];
            memory.extend_from_slice(kept);
            memory.resize(memory.len() + len - kept.len(), b' ');
        }
        let n = self.name_bytes.len();
        (0..known.len()).find(|&k| {
            let start = k * len;
            let mut window = memory[start..memory.len().min(start + n)].to_vec();
            window.resize(n, 0);
            window == self.name_bytes
        })
    }
}

impl Section {
    /// The dCL/dalpha factor AVL uses: 1 when absent or outside 0 < CLAF < 2.
    // Ported from AVL 3.52 ainput.f: INPUT (CLAF keyword)
    pub fn claf_used(&self) -> f64 {
        match self.claf {
            Some(c) if c > 0.0 && c < 2.0 => c,
            _ => 1.0,
        }
    }

    /// The polar AVL uses for this section: its own, else the surface's.
    pub fn cdcl_used<'a>(&'a self, surface: &'a Surface) -> Option<&'a CdCl> {
        self.cdcl.as_ref().or(surface.cdcl.as_ref())
    }
}

/// A `CDCL` profile-drag polar: three (CL, CD) points as written.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CdCl {
    /// `CL1 CD1 CL2 CD2 CL3 CD3` as (CL, CD) pairs, in file order.
    pub points: [[f64; 2]; 3],
}

impl CdCl {
    /// The points ordered as AVL stores them: (CLneg, CDneg), (CL at CDmin, CDmin),
    /// (CLpos, CDpos). Ties go to the first point, as in AVL.
    // Ported from AVL 3.52 ainput.f: INPUT (CDCL keyword, LMIN/LMID/LMAX)
    pub fn ordered(&self) -> [[f64; 2]; 3] {
        let p = &self.points;
        let (lmin, lmax) = self.lmin_lmax();
        if lmin == lmax {
            // See `is_unordered`: AVL would index out of bounds here
            // (LMID = 4); keep the points as written instead.
            return *p;
        }
        // The indices 0, 1, 2 add up to 3, which gives the remaining one.
        let lmid = 3 - (lmin + lmax);
        [p[lmin], p[lmid], p[lmax]]
    }

    /// Whether AVL's LMIN/LMAX search finds no order: no CL value is above or
    /// below the first one (all equal, or NaN, where no comparison is true). AVL then
    /// sets LMID = 4 and reads past its arrays for the middle point, so what
    /// it stores there is whatever lies in memory; its CLneg and CLpos are
    /// both the first point. [`CdCl::ordered`] keeps the points as written.
    pub fn is_unordered(&self) -> bool {
        let (lmin, lmax) = self.lmin_lmax();
        lmin == lmax
    }

    /// The points as AVL prints them while it loads the file it is started
    /// with: [`CdCl::ordered`], and for a polar without an order (see
    /// [`CdCl::is_unordered`]) its first point, zeros, and its first point again.
    ///
    /// The zeros are what stood behind AVL's arrays in each of 225 starts on
    /// the 9 recorded files with such a polar (T3115). A file loaded later in
    /// the session, after another command, finds an address of its memory there
    /// in some runs: the drag bucket's `CDmin` is then `-0.00000`, or 0 without
    /// the next section's "no polar".
    // Ported from AVL 3.52 ainput.f: INPUT (CDCL keyword, LMID = 4)
    pub fn as_printed(&self) -> [[f64; 2]; 3] {
        if self.is_unordered() {
            [self.points[0], [0.0; 2], self.points[0]]
        } else {
            self.ordered()
        }
    }

    /// AVL's `LMIN`, `LMAX` (from 0): the first smallest and the first
    /// largest CL, compared with strict `<` and `>` from the first point.
    // Ported from AVL 3.52 ainput.f: INPUT (CDCL keyword, LMIN/LMAX loop)
    fn lmin_lmax(&self) -> (usize, usize) {
        let p = &self.points;
        let (mut lmax, mut lmin) = (0, 0);
        for l in 1..3 {
            if p[l][0] > p[lmax][0] {
                lmax = l;
            }
            if p[l][0] < p[lmin][0] {
                lmin = l;
            }
        }
        (lmin, lmax)
    }
}

/// Where a section's airfoil shape comes from.
#[derive(Debug, Clone, PartialEq)]
pub enum Airfoil {
    /// `NACA`: a 4-digit NACA designation, read as a whole number (`0012` is 12).
    Naca(i32),
    /// `AIRFOIL`: x, y coordinates listed in the file itself.
    Coordinates(Vec<[f64; 2]>),
    /// `AFILE`: an airfoil coordinate file, relative to the `.avl` file's folder.
    File(String),
}

/// An airfoil and the optional chord range of it that is used.
#[derive(Debug, Clone, PartialEq)]
pub struct AirfoilSpec {
    /// The airfoil shape.
    pub shape: Airfoil,
    /// Optional `X1 X2` after the keyword: the x/c range of the airfoil to use, as written.
    pub x_range: Option<[f64; 2]>,
}

impl AirfoilSpec {
    /// The x/c range AVL uses: the written range clamped to 0..1, or the whole airfoil.
    // Ported from AVL 3.52 ainput.f: INPUT (XFMIN = MAX(0,..), XFMAX = MIN(1,..))
    pub fn x_range_used(&self) -> [f64; 2] {
        range_used(self.x_range)
    }

    /// `false` when only part of the airfoil is used ([`range_is_full`]).
    pub fn full_range(&self) -> bool {
        range_is_full(self.x_range)
    }
}

/// A written `X1 X2` range clamped to 0..1, or the whole airfoil
/// ([`AirfoilSpec::x_range_used`]).
pub(crate) fn range_used(x_range: Option<[f64; 2]>) -> [f64; 2] {
    match x_range {
        Some([a, b]) => [a.max(0.0), b.min(1.0)],
        None => [0.0, 1.0],
    }
}

/// `false` when an airfoil keyword's optional x/c range (as written) uses
/// only part of the airfoil: after clamping to 0..1, it starts above 0.01 or
/// ends below 0.99. AVL then clears the surface's `LRANGE`.
// Ported from AVL 3.52 ainput.f: INPUT (IF((XFMIN .GT. 0.01) .OR. (XFMAX .LT. 0.99)) LRANGE = .FALSE.)
pub fn range_is_full(x_range: Option<[f64; 2]>) -> bool {
    let [a, b] = match x_range {
        Some([a, b]) => [a.max(0.0), b.min(1.0)],
        None => [0.0, 1.0],
    };
    !(a > 0.01 || b < 0.99)
}

/// A `BODY` block: a fuselage or nacelle modelled as a slender body.
#[derive(Debug, Clone, PartialEq)]
pub struct Body {
    /// Body name (line after `BODY`).
    pub name: String,
    /// `Nbody`: number of source-line nodes.
    pub n_body: i32,
    /// `Bspace`: lengthwise node spacing parameter.
    pub b_space: f64,
    /// `YDUPLICATE` y-location of the mirror plane, if the body is mirrored.
    pub y_duplicate: Option<f64>,
    /// `SCALE` factors for x, y, z (1 when absent).
    pub scale: [f64; 3],
    /// `TRANSLATE` offsets for x, y, z (0 when absent).
    pub translate: [f64; 3],
    /// `ANGLE` in degrees. AVL accepts it for bodies but does not use it.
    pub angle_deg: f64,
    /// Every `BFILE` line with a usable file name, in file order. The last one
    /// gives the shape ([`Body::file`]), but AVL drops the whole body as soon as
    /// any of them can't be used (see [`crate::avl::body_shapes`]).
    pub files: Vec<BodyFile>,
    /// `BSEC` lines. AVL 3.52 reads them but does not use them.
    pub sections: Vec<BodySection>,
    /// File line of `Nbody Bspace` (1-based; 0 for a body not read from a
    /// file).
    pub line: usize,
}

impl Body {
    /// A body with AVL's defaults, before any keyword is read.
    pub fn new(name: String, n_body: i32, b_space: f64) -> Self {
        Body {
            name,
            n_body,
            b_space,
            y_duplicate: None,
            scale: [1.0; 3],
            translate: [0.0; 3],
            angle_deg: 0.0,
            files: Vec::new(),
            sections: Vec::new(),
            line: 0,
        }
    }

    /// The `BFILE` that gives the body's shape: the last one.
    pub fn file(&self) -> Option<&BodyFile> {
        self.files.last()
    }
}

/// A `BFILE` line: body shape file and optional x/L range, as written.
#[derive(Debug, Clone, PartialEq)]
pub struct BodyFile {
    /// File name, relative to the `.avl` file's folder.
    pub path: String,
    /// Optional `X1 X2` range after the keyword, as written. AVL 3.52 reads
    /// it but never applies it to the body: the whole shape is used (checked
    /// against AVL on the `brange` scenarios, T194).
    pub x_range: Option<[f64; 2]>,
    /// Line number (from 1) of the line holding the file name.
    pub line: usize,
}

/// A `BSEC` line: `Xc Yc Zc Rady [Radz]` (Radz defaults to Rady).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BodySection {
    /// Section center.
    pub center: [f64; 3],
    /// Radius in y.
    pub rad_y: f64,
    /// Radius in z.
    pub rad_z: f64,
}

/// Spanwise vortex count and spacing.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SpanSpacing {
    /// `Nspanwise`: number of spanwise vortices.
    pub n_span: i32,
    /// `Sspace`: spanwise spacing parameter.
    pub s_space: f64,
}

impl Surface {
    /// A surface with AVL's defaults, before any keyword is read.
    pub fn new(name: String, n_chord: i32, c_space: f64, span: Option<SpanSpacing>) -> Self {
        Surface {
            name,
            line: 0,
            closed_at: None,
            n_chord,
            c_space,
            span,
            component: None,
            y_duplicate: None,
            scale: [1.0; 3],
            translate: [0.0; 3],
            angle_deg: 0.0,
            wake: true,
            albe: true,
            load: true,
            full_range: true,
            sections: Vec::new(),
            cdcl: None,
        }
    }
}

/// Fortran's `INT(R + 0.001)`, which AVL uses to read whole-number counts.
pub(crate) fn fortran_count(r: f64) -> i32 {
    (r + 0.001).trunc() as i32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn count_rounding_matches_fortran() {
        assert_eq!(fortran_count(12.0), 12);
        assert_eq!(fortran_count(11.9995), 12);
        assert_eq!(fortran_count(11.99), 11);
        assert_eq!(fortran_count(-1.5), -1);
    }

    #[test]
    fn airfoil_range_is_clamped() {
        let spec = |r| AirfoilSpec {
            shape: Airfoil::Naca(12),
            x_range: r,
        };
        assert_eq!(spec(None).x_range_used(), [0.0, 1.0]);
        assert!(spec(None).full_range());
        assert_eq!(spec(Some([-0.5, 1.5])).x_range_used(), [0.0, 1.0]);
        assert_eq!(spec(Some([0.1, 0.8])).x_range_used(), [0.1, 0.8]);
        assert!(!spec(Some([0.1, 0.8])).full_range());
        assert!(spec(Some([0.005, 0.995])).full_range());
    }

    #[test]
    fn claf_outside_range_means_one() {
        let mut s = Section {
            line: 0,
            xle: [0.0; 3],
            chord: 1.0,
            ainc_deg: 0.0,
            span: None,
            airfoil: None,
            claf: None,
            cdcl: None,
            controls: Vec::new(),
            designs: Vec::new(),
        };
        assert_eq!(s.claf_used(), 1.0);
        s.claf = Some(1.1);
        assert_eq!(s.claf_used(), 1.1);
        for bad in [0.0, -1.0, 2.0, 3.0] {
            s.claf = Some(bad);
            assert_eq!(s.claf_used(), 1.0, "{bad}");
        }
    }

    #[test]
    fn cdcl_is_ordered_by_cl() {
        let c = CdCl {
            points: [[0.5, 0.01], [1.2, 0.02], [-0.4, 0.015]],
        };
        assert_eq!(c.ordered(), [[-0.4, 0.015], [0.5, 0.01], [1.2, 0.02]]);
        let sorted = CdCl {
            points: [[-0.4, 0.015], [0.5, 0.01], [1.2, 0.02]],
        };
        assert_eq!(sorted.ordered(), sorted.points);
        let flat = CdCl {
            points: [[0.5, 0.01], [0.5, 0.02], [0.5, 0.03]],
        };
        assert_eq!(flat.ordered(), flat.points);
    }

    #[test]
    fn range_is_full_follows_avl_limits() {
        assert!(range_is_full(None));
        assert!(range_is_full(Some([0.01, 0.99])));
        assert!(range_is_full(Some([-1.0, 2.0])));
        assert!(range_is_full(Some([0.0, 1.0])));
        assert!(!range_is_full(Some([0.010000001, 1.0])));
        assert!(!range_is_full(Some([0.0, 0.98999999])));
        assert!(!range_is_full(Some([0.5, 0.4])));
    }

    #[test]
    fn new_surface_has_avl_defaults() {
        let s = Surface::new("Wing".into(), 8, 1.0, None);
        assert_eq!(s.scale, [1.0; 3]);
        assert_eq!(s.translate, [0.0; 3]);
        assert!(s.wake && s.albe && s.load && s.full_range);
        assert_eq!(s.component, None);
    }
}
