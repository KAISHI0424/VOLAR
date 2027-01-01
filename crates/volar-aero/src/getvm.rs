//! AVL's spanwise shear and bending moment (the `VM` command, `OUTVM` in
//! getvm.f): each surface's spanloading integrated from the tip inward.

use volar_geom::Vec3;
use volar_geom::mesh::Mesh;
use volar_io::fortran_fmt::{fortran_f, fortran_g, fortran_list_real};

use crate::outtot::byte_field;
use crate::sfforc::{References, StripForce};

/// One station of a surface's shear and bending-moment curve.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ShearStation {
    /// `2Y/Bref`: the station's y over the half span.
    pub y: f64,
    /// `Vz/(q*Sref)`: the shear.
    pub shear: f64,
    /// `Mx/(q*Bref*Sref)`: the bending moment. AVL turns its sign on a
    /// surface whose middle lies at a negative y, so an upward load bends the
    /// right wing by a positive and the left wing by a negative moment.
    pub moment: f64,
}

/// One surface's shear and bending moment.
#[derive(Debug, Clone, PartialEq)]
pub struct SurfaceShear {
    /// `2Ymin/Bref`: the smallest y of the surface's leading bound legs
    /// (of the strips' edges where a surface has no vortices, T1312).
    pub y_min: f64,
    /// `2Ymax/Bref`.
    pub y_max: f64,
    /// The inboard edge of the first strip.
    pub root: ShearStation,
    /// One station per strip, at the strip's leading-edge y, in strip
    /// order.
    pub strips: Vec<ShearStation>,
    /// The outboard edge of the last strip: zero shear and moment.
    pub tip: ShearStation,
}

impl SurfaceShear {
    /// T3961: the curve's stations, from the root to the tip.
    pub fn stations(&self) -> impl Iterator<Item = &ShearStation> {
        std::iter::once(&self.root)
            .chain(&self.strips)
            .chain(std::iter::once(&self.tip))
    }

    /// The sign that AVL gives the moments of an upward load: -1 on a surface
    /// whose middle lies at a negative y.
    #[must_use]
    pub fn side(&self) -> f64 {
        if self.y_min + self.y_max < 0.0 {
            -1.0
        } else {
            1.0
        }
    }

    /// T3961: the shear and the bending moment of the largest size along the
    /// span, each with its sign: positive for a load along the strips'
    /// normals, upward on a wing, on the left half too.
    #[must_use]
    pub fn largest(&self) -> (f64, f64) {
        let largest = |of: fn(&ShearStation) -> f64| (self.stations().map(of)).fold(0.0, larger);
        (largest(|s| s.shear), self.side() * largest(|s| s.moment))
    }
}

/// The number of the two with the larger size; NaN once one is.
pub(crate) fn larger(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.abs() <= a.abs() {
        a
    } else {
        b
    }
}

/// OUTVM's curves of every surface from the strips' spanloading `cnc`
/// (`CNC`, one per strip of `mesh`).
///
/// The loads are summed with the trapezoid rule from the last strip of a
/// surface to its first, in steps of the mean of two neighbouring strip
/// widths (the first step is half the last strip's width, with no load at
/// the tip). The root values add half a step more, and AVL takes that
/// step's length from the last pair of strips rather than from the first
/// strip's own width; VOLAR keeps that. The moment is about the y of each
/// station, not about the centre line.
///
/// # Panics
/// If `cnc` does not hold one value per strip.
// Ported from AVL 3.52 getvm.f: OUTVM
#[must_use]
pub fn shear_bending(mesh: &Mesh, cnc: &[f64], refs: References) -> Vec<SurfaceShear> {
    assert_eq!(cnc.len(), mesh.strips.len(), "one CNC per strip");
    let (sref, bref) = (refs.sref, refs.bref);
    mesh.surfaces
        .iter()
        .map(|surface| {
            let j1 = surface.first_strip;
            let jn = j1 + surface.n_span;
            let strips = &mesh.strips[j1..jn];

            let (mut y_min, mut y_max) = (1.0e10f64, -1.0e10f64);
            for strip in strips {
                let (left, right) = strip.first_leg(mesh);
                y_min = y_min.min(left.y).min(right.y);
                y_max = y_max.max(left.y).max(right.y);
            }

            let (mut cnc_last, mut bm_last, mut w_last, mut v_last) = (0.0, 0.0, 0.0, 0.0);
            let mut dy = 0.0;
            let mut curve = vec![(0.0, 0.0); strips.len()];
            for (jj, strip) in strips.iter().enumerate().rev() {
                let c = cnc[j1 + jj];
                dy = 0.5 * (strip.width + w_last);
                let v = v_last + 0.5 * (c + cnc_last) * dy;
                let bm = bm_last + 0.5 * (v + v_last) * dy;
                curve[jj] = (v, bm);
                v_last = v;
                bm_last = bm;
                cnc_last = c;
                w_last = strip.width;
            }
            let v_root = v_last + cnc_last * 0.5 * dy;
            let bm_root = bm_last + 0.5 * (v_root + v_last) * 0.5 * dy;

            let (first, last) = (&strips[0], &strips[strips.len() - 1]);
            let (y_root, y_tip) = if surface.reflected {
                (first.le_right.y, last.le_left.y)
            } else {
                (first.le_left.y, last.le_right.y)
            };
            let dir = if y_min + y_max < 0.0 { -1.0 } else { 1.0 };
            let station = |y: f64, v: f64, bm: f64| ShearStation {
                y: 2.0 * y / bref,
                shear: v / sref,
                moment: dir * bm / sref / bref,
            };
            SurfaceShear {
                y_min: 2.0 * y_min / bref,
                y_max: 2.0 * y_max / bref,
                root: station(y_root, v_root, bm_root),
                strips: strips
                    .iter()
                    .zip(&curve)
                    .map(|(s, (v, bm))| station(s.le.y, *v, *bm))
                    .collect(),
                tip: station(y_tip, 0.0, 0.0),
            }
        })
        .collect()
}

/// The torsional moment along each surface (T2668, VOLAR's own; OUTVM has
/// shear and bending only), `T/(q*Bref*Sref)` at [`shear_bending`]'s
/// stations: the root, each strip and the tip (zero).
///
/// The elastic axis runs through the point `at` of every strip's chord (0
/// the leading edge, 1 the trailing edge, `x` aft). A station's torsion is
/// the moment about the axis there of what the surface carries outboard of
/// it: every strip further out, and half of the station's own strip, whose
/// middle it is; the root carries all of them. The strips' forces and
/// moments are SFFORC's (`strips`, [`crate::Solution::strips`]), drag and the
/// section polars' moments included.
///
/// The axis points from the left to the right edge of the station's strip,
/// so on a wing (either side) a positive torsion twists the nose up.
///
/// # Panics
/// If `strips` does not hold one entry per strip of `mesh`.
#[must_use]
pub fn torsion(mesh: &Mesh, strips: &[StripForce], refs: References, at: f64) -> Vec<Vec<f64>> {
    assert_eq!(strips.len(), mesh.strips.len(), "one force per strip");
    let sub = |a: Vec3, b: Vec3| Vec3::new(a.x - b.x, a.y - b.y, a.z - b.z);
    let add = |a: Vec3, b: Vec3| Vec3::new(a.x + b.x, a.y + b.y, a.z + b.z);
    let times = |a: Vec3, k: f64| Vec3::new(a.x * k, a.y * k, a.z * k);
    let cross = |a: Vec3, b: Vec3| {
        Vec3::new(
            a.y * b.z - a.z * b.y,
            a.z * b.x - a.x * b.z,
            a.x * b.y - a.y * b.x,
        )
    };
    let on_axis = |le: Vec3, chord: f64| Vec3::new(le.x + at * chord, le.y, le.z);
    // The moment `m` along the axis from `l` to `r`.
    let along = |m: Vec3, l: Vec3, r: Vec3| {
        let e = sub(r, l);
        let size = (e.x * e.x + e.y * e.y + e.z * e.z).sqrt();
        if size == 0.0 {
            0.0
        } else {
            (m.x * e.x + m.y * e.y + m.z * e.z) / size / refs.sref / refs.bref
        }
    };
    mesh.surfaces
        .iter()
        .enumerate()
        .map(|(n, surface)| {
            let zero = Vec3::new(0.0, 0.0, 0.0);
            let range = mesh.surface_strips(n);
            let mut out = vec![0.0; range.len() + 2];
            // What is carried outboard: its force, and its moment about `p`.
            let (mut force, mut moment, mut p) = (zero, zero, zero);
            for (k, j) in range.enumerate().rev() {
                let (s, f) = (&mesh.strips[j], &strips[j]);
                let here = on_axis(s.le, s.chord);
                moment = add(moment, cross(sub(p, here), force));
                p = here;
                // The strip's own, moved from its quarter-chord point.
                let area = s.chord * s.width;
                let own = times(f.cf, area);
                let arm = Vec3::new((0.25 - at) * s.chord, 0.0, 0.0);
                let own_moment = add(times(f.cm_c4, area * s.chord), cross(arm, own));
                let (l, r) = (
                    on_axis(s.le_left, s.chord_left),
                    on_axis(s.le_right, s.chord_right),
                );
                out[k + 1] = along(add(moment, times(own_moment, 0.5)), l, r);
                force = add(force, own);
                moment = add(moment, own_moment);
                if k == 0 {
                    let edge = if surface.reflected { r } else { l };
                    out[0] = along(add(moment, cross(sub(p, edge), force)), l, r);
                }
            }
            out
        })
        .collect()
}

/// The head of the VM listings: the configuration's title and the state.
#[derive(Debug, Clone, Copy)]
pub struct ShearHeader<'a> {
    /// `TITLE` (the first 60 bytes print).
    pub title: &'a str,
    /// `AMACH`, `ALFA` and `BETA` in degrees, `CLTOT`.
    pub mach: f64,
    pub alpha: f64,
    pub beta: f64,
    pub cl: f64,
    /// `SREF` and `BREF` print; `CREF` does not.
    pub refs: References,
}

/// OUTVM's text: the listing AVL's `VM` command writes to a file. Per
/// surface its number and name (the name on a line of its own, all 40
/// bytes: FORMAT `(A,I3,A)` runs out before `STITLE`), its y range in
/// list-directed output, and its curve in `F10.4,G14.6,3X,G14.6`.
/// `surfaces` holds each surface's name (`STITLE`) and curve in order.
// Ported from AVL 3.52 getvm.f: OUTVM (the listing)
#[must_use]
pub fn shear_bending_text(head: &ShearHeader, surfaces: &[(&str, &SurfaceShear)]) -> String {
    listing(head, surfaces, None)
}

/// [`shear_bending_text`] with a fourth column (T2668, VOLAR's own):
/// [`torsion`]'s value at each station, one list per surface.
///
/// # Panics
/// If `torsion` does not hold one value per station.
#[must_use]
pub fn shear_torsion_text(
    head: &ShearHeader,
    surfaces: &[(&str, &SurfaceShear)],
    torsion: &[Vec<f64>],
) -> String {
    assert_eq!(torsion.len(), surfaces.len(), "one torsion per surface");
    listing(head, surfaces, Some(torsion))
}

/// OUTVM's listing, with the torsion's column when it is given.
fn listing(
    head: &ShearHeader,
    surfaces: &[(&str, &SurfaceShear)],
    torsion: Option<&[Vec<f64>]>,
) -> String {
    let f83 = |x: f64| fortran_f(x, 8, 3);
    let mut out = format!(
        "\n Shear/q and Bending Moment/q vs Y\n  Configuration: {}\n  Mach  = {}\n  \
         alpha = {}    CLtot = {}\n  beta  = {}\n\n  Sref  = {}\n  Bref  = {}\n",
        byte_field(head.title, 60),
        f83(head.mach),
        f83(head.alpha),
        f83(head.cl),
        f83(head.beta),
        fortran_f(head.refs.sref, 11, 5),
        fortran_f(head.refs.bref, 11, 5),
    );
    for (n, (name, s)) in surfaces.iter().enumerate() {
        // List-directed records start with a blank.
        out += "   \n";
        out += &format!(" Surface: {:>3}  \n{}\n", n + 1, byte_field(name, 40));
        out += &format!("     2Ymin/Bref = {}\n", fortran_list_real(s.y_min));
        out += &format!("     2Ymax/Bref = {}\n", fortran_list_real(s.y_max));
        out += "   2Y/Bref      Vz/(q*Sref)      Mx/(q*Bref*Sref)";
        let torsion = torsion.map(|t| &t[n]);
        if let Some(t) = torsion {
            assert_eq!(t.len(), s.strips.len() + 2, "one torsion per station");
            out += "   T/(q*Bref*Sref)";
        }
        out.push('\n');
        for (k, p) in std::iter::once(&s.root)
            .chain(&s.strips)
            .chain([&s.tip])
            .enumerate()
        {
            out += &format!(
                "{}{}   {}{}\n",
                fortran_f(p.y, 10, 4),
                fortran_g(p.shear, 14, 6),
                fortran_g(p.moment, 14, 6),
                torsion.map_or(String::new(), |t| format!("   {}", fortran_g(t[k], 14, 6)))
            );
        }
    }
    out
}
