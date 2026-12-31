//! A surface's spanwise strips, as AVL's `MAKESURF` builds them from the
//! spanwise nodes ([`crate::span`]) and the placed sections
//! ([`crate::placement`]), before the chordwise vortices.

use volar_io::avl::{SPAN_VORTEX_LIMIT, Section, Surface};
use volar_math::Portable;

use crate::Vec3;
use crate::placement::{PlacedInterval, Placement, SectionInput, place_interval};
use crate::span::{SpanNodes, SpanSpacingStop, by_section, section_arc_lengths, uniform};

/// One spanwise strip of a surface.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Strip {
    /// Leading edge at the strip's first edge (`RLE1`).
    pub le1: Vec3,
    /// Leading edge at the strip's second edge (`RLE2`).
    pub le2: Vec3,
    /// Leading edge at the strip's control point (`RLE`).
    pub le: Vec3,
    /// Chord at the first edge (`CHORD1`).
    pub chord1: f64,
    /// Chord at the second edge (`CHORD2`).
    pub chord2: f64,
    /// Chord at the control point (`CHORD`).
    pub chord: f64,
    /// Strip width in the y-z plane (`WSTRIP`).
    pub width: f64,
    /// Leading-edge sweep slope of the strip's section interval: dx/dwidth
    /// (`TANLE`).
    pub tan_le: f64,
    /// Trailing-edge sweep slope of the interval (`TANTE`).
    pub tan_te: f64,
    /// Incidence at the first edge, radians (`AINC1`).
    pub ainc1: f64,
    /// Incidence at the second edge, radians (`AINC2`).
    pub ainc2: f64,
    /// Incidence at the control point, radians (`AINC`).
    pub ainc: f64,
    /// The strip's section interval: from section `section` to `section + 1`
    /// (from 0; AVL's `ISEC` less 1).
    pub section: usize,
    /// The control point's fraction of the interval's arc length (`FC`).
    pub frac: f64,
}

/// The spanwise nodes of `surface`, as `MAKESURF` sets them: the sections'
/// y-z arc lengths from their leading edges as written (before `SCALE` and
/// `TRANSLATE`, as in AVL), then with no surface `Nspanwise` (or 0) each
/// interval's own `Nspan` and `Sspace` (0 and 0 when the section gives none),
/// otherwise the surface's `Nspanwise` (capped at [`SPAN_VORTEX_LIMIT`], as
/// AVL caps it with its "Increase KSMAX" message) and `Sspace`.
///
/// The edges and control points sit in AVL's overlapping arrays: with
/// exactly 500 strips the first control point is the last edge, as in AVL
/// (see `span.rs`).
///
/// # Errors
/// AVL's stop when two sections land on the same node
/// ([`crate::span::span_nodes_uniform`]).
// Ported from AVL 3.52 amake.f: MAKESURF (lines 89-226: NVS capped at KSMAX, YZLEN, YPT/YCP/IPTLOC)
pub fn surface_span_nodes(surface: &Surface) -> Result<SpanNodes, SpanSpacingStop> {
    let xyzles: Vec<Vec3> = surface
        .sections
        .iter()
        .map(|c| Vec3::new(c.xle[0], c.xle[1], c.xle[2]))
        .collect();
    let yzlen = section_arc_lengths(&xyzles);
    match surface.span.as_ref().filter(|s| s.n_span != 0) {
        Some(span) => uniform(
            &yzlen,
            span.n_span.min(SPAN_VORTEX_LIMIT),
            span.s_space,
            true,
        ),
        None => {
            let (nspans, sspaces): (Vec<usize>, Vec<f64>) = surface
                .sections
                .iter()
                .map(|c| {
                    c.span.as_ref().map_or((0, 0.0), |s| {
                        (usize::try_from(s.n_span).unwrap_or(0), s.s_space)
                    })
                })
                .unzip();
            Ok(by_section(&yzlen, &nspans, &sspaces, true))
        }
    }
}

/// The strips of one section interval: from edge `nodes.section_edge[isec]`
/// to edge `nodes.section_edge[isec + 1]`, each strip's edges and control
/// point placed by their fractions of the interval's arc length between the
/// placed sections. The incidence at each place comes from the interpolated
/// `chord sin` and `chord cos` (an `atan2`), not from interpolating the
/// angles, as in AVL.
///
/// # Panics
/// If `isec + 1` is not a section of `nodes`.
// Ported from AVL 3.52 amake.f: MAKESURF (lines 334-385: strips of a section interval)
pub fn interval_strips(iv: &PlacedInterval, nodes: &SpanNodes, isec: usize) -> Vec<Strip> {
    let (iptl, iptr) = (nodes.section_edge[isec], nodes.section_edge[isec + 1]);
    let ypt = &nodes.edges;
    let (l, r) = (iv.left, iv.right);
    let lerp = |f: f64| {
        Vec3::new(
            (1.0 - f) * l.le.x + f * r.le.x,
            (1.0 - f) * l.le.y + f * r.le.y,
            (1.0 - f) * l.le.z + f * r.le.z,
        )
    };
    let chord = |f: f64| (1.0 - f) * l.chord + f * r.chord;
    let ainc = |f: f64| {
        let chsin = l.chsin + f * (r.chsin - l.chsin);
        let chcos = l.chcos + f * (r.chcos - l.chcos);
        chsin.patan2(chcos)
    };
    let span = ypt[iptr] - ypt[iptl];
    let tan_le = (r.le.x - l.le.x) / iv.width;
    let tan_te = (r.le.x + r.chord - l.le.x - l.chord) / iv.width;
    (iptl..iptr.max(iptl))
        .map(|ipt1| {
            let f1 = (ypt[ipt1] - ypt[iptl]) / span;
            let f2 = (ypt[ipt1 + 1] - ypt[iptl]) / span;
            let fc = (nodes.control_points[ipt1] - ypt[iptl]) / span;
            Strip {
                le1: lerp(f1),
                le2: lerp(f2),
                le: lerp(fc),
                chord1: chord(f1),
                chord2: chord(f2),
                chord: chord(fc),
                width: (f2 - f1).abs() * iv.width,
                tan_le,
                tan_te,
                ainc1: ainc(f1),
                ainc2: ainc(f2),
                ainc: ainc(fc),
                section: isec,
                frac: fc,
            }
        })
        .collect()
}

/// Every strip of `surface` (not its `YDUPLICATE` image), root to tip, as
/// `MAKESURF` builds them.
///
/// # Errors
/// AVL's stop on the spanwise spacing ([`surface_span_nodes`]).
pub fn surface_strips(surface: &Surface) -> Result<Vec<Strip>, SpanSpacingStop> {
    let nodes = surface_span_nodes(surface)?;
    let p = Placement::of_surface(surface);
    let secs = SectionInput::of_surface(surface);
    Ok(secs
        .windows(2)
        .enumerate()
        .flat_map(|(isec, w)| interval_strips(&place_interval(&p, &w[0], &w[1]), &nodes, isec))
        .collect())
}

/// A strip's lift-slope factor and profile-drag polar, as `MAKESURF` sets
/// them.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StripPolar {
    /// The dCL/dalpha factor at the strip (`CLAFC`): the sections' factors
    /// blended by the control point's fraction and the chord ratios.
    pub claf: f64,
    /// The CD(CL) polar (`CLCD(1:6)`): CLneg, CD at CLneg, CL at CDmin,
    /// CDmin, CLpos, CD at CLpos, blended from the sections'.
    pub clcd: [f64; 6],
    /// Whether the strip has a polar (`LVISCSTRP`): its CDmin is not 0.
    pub viscous: bool,
}

/// A section's polar as AVL stores it (`CLCDSEC(1:6)`): its own `CDCL`,
/// else the surface's, in AVL's order ([`volar_io::avl::CdCl::ordered`]);
/// all zeros without one.
// Ported from AVL 3.52 ainput.f: INPUT (SECTION: CLCDSEC from CLCDSRF; CDCL keyword)
pub fn section_clcd(section: &Section, surface: &Surface) -> [f64; 6] {
    section.cdcl_used(surface).map_or([0.0; 6], |c| {
        let [a, b, d] = c.ordered();
        [a[0], a[1], b[0], b[1], d[0], d[1]]
    })
}

/// The lift-slope factor and polar of `strip`, from the placed sections of
/// its interval `iv` (their scaled chords) and the two sections' factors
/// (`claf_l`, `claf_r`, as [`Section::claf_used`] gives them) and polars
/// (`clcd_l`, `clcd_r`, as [`section_clcd`] gives them).
// Ported from AVL 3.52 amake.f: MAKESURF (lines 469-490: CLCD, LVISCSTRP, CLAFC)
pub fn strip_polar(
    iv: &PlacedInterval,
    strip: &Strip,
    (claf_l, claf_r): (f64, f64),
    (clcd_l, clcd_r): (&[f64; 6], &[f64; 6]),
) -> StripPolar {
    let fc = strip.frac;
    let clcd: [f64; 6] = std::array::from_fn(|l| (1.0 - fc) * clcd_l[l] + fc * clcd_r[l]);
    let chordc = strip.chord;
    let claf =
        (1.0 - fc) * (iv.left.chord / chordc) * claf_l + fc * (iv.right.chord / chordc) * claf_r;
    StripPolar {
        claf,
        clcd,
        viscous: clcd[3] != 0.0,
    }
}

/// [`strip_polar`] for every strip of `surface` (not its `YDUPLICATE`
/// image), in the order of [`surface_strips`].
///
/// # Errors
/// AVL's stop on the spanwise spacing ([`surface_span_nodes`]).
pub fn surface_strip_polars(surface: &Surface) -> Result<Vec<StripPolar>, SpanSpacingStop> {
    let nodes = surface_span_nodes(surface)?;
    let p = Placement::of_surface(surface);
    let secs = SectionInput::of_surface(surface);
    let clcd: Vec<[f64; 6]> = surface
        .sections
        .iter()
        .map(|c| section_clcd(c, surface))
        .collect();
    let claf: Vec<f64> = surface.sections.iter().map(Section::claf_used).collect();
    Ok(secs
        .windows(2)
        .enumerate()
        .flat_map(|(isec, w)| {
            let iv = place_interval(&p, &w[0], &w[1]);
            interval_strips(&iv, &nodes, isec)
                .iter()
                .map(|st| {
                    strip_polar(
                        &iv,
                        st,
                        (claf[isec], claf[isec + 1]),
                        (&clcd[isec], &clcd[isec + 1]),
                    )
                })
                .collect::<Vec<_>>()
        })
        .collect())
}

/// The strips of a surface's `YDUPLICATE` image in the plane `y = y_dup`
/// (the value as written, not scaled or translated, as AVL uses it), in the
/// order of `strips`. Each image strip runs the other way: its first edge is
/// the mirrored second edge of its strip, with the chords and edge
/// incidences swapped; the sweep slope `tan_le` changes sign; the control
/// point, chord, width, incidence, section and fraction stay.
///
/// AVL's SDUPL never sets an image's `TANTE`, so it stays at the zero its
/// arrays start with (AVL itself never reads `TANTE`); `tan_te` is 0 here,
/// as AVL prints it. The image's polars are its strips' polars unchanged
/// (`CLCD` and `LVISCSTRP` copied).
// Ported from AVL 3.52 amake.f: SDUPL (lines 776-832: image strips)
pub fn image_strips(strips: &[Strip], y_dup: f64) -> Vec<Strip> {
    strips
        .iter()
        .map(|s| Strip {
            le1: crate::vec::mirror_y(s.le2, y_dup),
            le2: crate::vec::mirror_y(s.le1, y_dup),
            le: crate::vec::mirror_y(s.le, y_dup),
            chord1: s.chord2,
            chord2: s.chord1,
            chord: s.chord,
            width: s.width,
            tan_le: -s.tan_le,
            tan_te: 0.0,
            ainc1: s.ainc2,
            ainc2: s.ainc1,
            ainc: s.ainc,
            section: s.section,
            frac: s.frac,
        })
        .collect()
}

/// Whether two strips, each given by the leading edge and chord of its two
/// edges, lie at one place to within `tol`, their edges in either order
/// (T3820). With the same chordwise spacing their vortices then coincide,
/// whatever the sections' angles and shapes, which turn the normals alone.
pub fn same_place(a: [(Vec3, f64); 2], b: [(Vec3, f64); 2], tol: f64) -> bool {
    let near = |(p, c): (Vec3, f64), (q, d): (Vec3, f64)| {
        [p.x - q.x, p.y - q.y, p.z - q.z, c - d]
            .iter()
            .all(|x| x.abs() <= tol)
    };
    (near(a[0], b[0]) && near(a[1], b[1])) || (near(a[0], b[1]) && near(a[1], b[0]))
}

/// One chordwise vortex element of a strip, as `MAKESURF` places it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Vortex {
    /// The bound leg's end on the strip's first edge (`RV1`).
    pub rv1: Vec3,
    /// The bound leg's end on the strip's second edge (`RV2`).
    pub rv2: Vec3,
    /// The bound leg's middle, on the strip's control-point line (`RV`).
    pub rv: Vec3,
    /// The control point (`RC`), placed by the strip's lift-slope factor.
    pub rc: Vec3,
    /// The source point (`RS`).
    pub rs: Vec3,
    /// The element's chordwise length (`DXV`).
    pub dxv: f64,
    /// The strip's chord at its control point (`CHORDV`).
    pub chordv: f64,
}

/// The vortices of `strip`: `n_chord` elements (AVL's `NVC`: `Nchordwise`
/// cut to 0..=[`volar_io::avl::CHORD_VORTEX_LIMIT`]) spaced by
/// [`crate::spacing::cspacer`] with the surface's `Cspace` and the strip's
/// lift-slope factor `claf` ([`StripPolar::claf`]).
// Ported from AVL 3.52 amake.f: MAKESURF (lines 491-534: CSPACER, RV1, RV2, RV, RC, RS, DXV, CHORDV)
pub fn strip_vortices(strip: &Strip, n_chord: i32, c_space: f64, claf: f64) -> Vec<Vortex> {
    let nvc = n_chord.clamp(0, volar_io::avl::CHORD_VORTEX_LIMIT) as usize;
    if nvc == 0 {
        return Vec::new();
    }
    let sp = crate::spacing::cspacer(nvc, c_space, claf);
    let chordc = strip.chord;
    let at = |p: Vec3, dx: f64| Vec3::new(p.x + dx, p.y, p.z);
    (0..nvc)
        .map(|i| Vortex {
            rv1: at(strip.le1, sp.vortex[i] * strip.chord1),
            rv2: at(strip.le2, sp.vortex[i] * strip.chord2),
            rv: at(strip.le, sp.vortex[i] * chordc),
            rc: at(strip.le, sp.control[i] * chordc),
            rs: at(strip.le, sp.source[i] * chordc),
            dxv: (sp.edges[i + 1] - sp.edges[i]) * chordc,
            chordv: chordc,
        })
        .collect()
}

/// [`strip_vortices`] for every strip of `surface` (not its `YDUPLICATE`
/// image), one list per strip in the order of [`surface_strips`].
///
/// # Errors
/// AVL's stop on the spanwise spacing ([`surface_span_nodes`]).
pub fn surface_vortices(surface: &Surface) -> Result<Vec<Vec<Vortex>>, SpanSpacingStop> {
    let strips = surface_strips(surface)?;
    let polars = surface_strip_polars(surface)?;
    Ok(strips
        .iter()
        .zip(&polars)
        .map(|(s, p)| strip_vortices(s, surface.n_chord, surface.c_space, p.claf))
        .collect())
}

/// The name of a surface's `YDUPLICATE` image, as SDUPL makes it: the
/// surface's name without trailing blanks, then ` (YDUP)`, kept to AVL's
/// 40-byte `STITLE` ([`volar_io::avl::NAME_LENGTH`]) with trailing blanks
/// removed, so a long name loses part or all of the suffix.
///
/// AVL counts bytes: one per character of a file read as Latin-1
/// (`latin1`), the UTF-8 bytes otherwise. A UTF-8 character that would be
/// split by the cut is dropped whole (AVL keeps its first bytes).
// Ported from AVL 3.52 amake.f: SDUPL (STITLE(NNI) = STITLE(NN)(1:K) // ' (' // MSG // ')')
pub fn image_surface_name(name: &str, latin1: bool) -> String {
    let full = format!("{} (YDUP)", name.trim_end_matches(' '));
    let mut used = 0;
    let mut cut = full.len();
    for (b, c) in full.char_indices() {
        let w = if latin1 { 1 } else { c.len_utf8() };
        if used + w > volar_io::avl::NAME_LENGTH {
            cut = b;
            break;
        }
        used += w;
    }
    full[..cut].trim_end_matches(' ').to_string()
}

/// The vortices of a surface's `YDUPLICATE` image in the plane `y = y_dup`
/// (as written), one list per strip in the order of `vortices` (the image
/// strips of [`image_strips`] in the same order). Each image element's bound
/// leg runs the other way (its first end is the mirrored second end), so the
/// image keeps the same sense of positive circulation; the middle and the
/// control point are mirrored; `DXV` and `CHORDV` stay. The camber slopes
/// `SLOPEC` and `SLOPEV` are copied unchanged ([`surface_camber_slopes`]).
///
/// AVL's SDUPL does not set an image's source point `RS` (nor does AVL ever
/// read `RS`), so it stays at the zero AVL's arrays start with: `rs` is
/// zero here, as AVL prints it.
// Ported from AVL 3.52 amake.f: SDUPL (lines 841-860: image RV1, RV2, RV, RC, DXV, CHORDV, SLOPEC, SLOPEV)
pub fn image_vortices(vortices: &[Vec<Vortex>], y_dup: f64) -> Vec<Vec<Vortex>> {
    use crate::vec::mirror_y;
    vortices
        .iter()
        .map(|vs| {
            vs.iter()
                .map(|v| Vortex {
                    rv1: mirror_y(v.rv2, y_dup),
                    rv2: mirror_y(v.rv1, y_dup),
                    rv: mirror_y(v.rv, y_dup),
                    rc: mirror_y(v.rc, y_dup),
                    rs: Vec3::ZERO,
                    dxv: v.dxv,
                    chordv: v.chordv,
                })
                .collect()
        })
        .collect()
}

/// The camber slopes at every vortex of `surface`, one list per strip in the
/// order of [`surface_vortices`]: `[SLOPEC, SLOPEV]`, the blended section
/// slopes ([`crate::section::blended_slope`]) at the element's control point
/// and at its vortex. `shapes` holds the surface's section shapes in order
/// ([`crate::section::section_shape`]).
///
/// # Errors
/// AVL's stop on the spanwise spacing ([`surface_span_nodes`]).
///
/// # Panics
/// If `shapes` has fewer entries than the surface has sections.
// Ported from AVL 3.52 amake.f: MAKESURF (lines 517-528: SLOPEC, SLOPEV)
pub fn surface_camber_slopes(
    surface: &Surface,
    shapes: &[crate::section::SectionShape],
) -> Result<Vec<Vec<[f64; 2]>>, SpanSpacingStop> {
    let nodes = surface_span_nodes(surface)?;
    let p = Placement::of_surface(surface);
    let secs = SectionInput::of_surface(surface);
    let claf: Vec<f64> = surface.sections.iter().map(Section::claf_used).collect();
    let zero = [0.0; 6];
    let nvc = surface.n_chord.clamp(0, volar_io::avl::CHORD_VORTEX_LIMIT) as usize;
    let mut out = Vec::new();
    for (isec, w) in secs.windows(2).enumerate() {
        let iv = place_interval(&p, &w[0], &w[1]);
        for st in interval_strips(&iv, &nodes, isec) {
            if nvc == 0 {
                out.push(Vec::new());
                continue;
            }
            let clafc = strip_polar(&iv, &st, (claf[isec], claf[isec + 1]), (&zero, &zero)).claf;
            let sp = crate::spacing::cspacer(nvc, surface.c_space, clafc);
            let chords = [iv.left.chord, iv.right.chord, st.chord];
            let slope = |x: f64| {
                crate::section::blended_slope(&shapes[isec], &shapes[isec + 1], x, st.frac, chords)
            };
            out.push(
                (0..nvc)
                    .map(|i| [slope(sp.control[i]), slope(sp.vortex[i])])
                    .collect(),
            );
        }
    }
    Ok(out)
}

/// The aft-panel nodes of one vortex element: where the element's aft edge
/// (chord fraction `XPT(i+1)`) meets the section outline at each strip edge
/// (`XYN1`, `ZLON1`, `ZUPN1` at the first edge, `...2` at the second). The
/// outline stays in the x-z plane (AVL does not turn it with the dihedral).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PanelNodes {
    /// `XYN1`: x and y at the first edge.
    pub xy1: [f64; 2],
    /// `XYN2`: x and y at the second edge.
    pub xy2: [f64; 2],
    /// `ZLON1`, `ZUPN1`: lower and upper z at the first edge.
    pub z1: [f64; 2],
    /// `ZLON2`, `ZUPN2`: lower and upper z at the second edge.
    pub z2: [f64; 2],
}

/// What one of INPUT's section slots holds in AVL's outline arrays
/// (`XLASEC`, `ZLASEC`, `XUASEC`, `ZUASEC`): the section's own outline
/// first, then whatever earlier surfaces' sections in the same slot wrote
/// past it. Points past the end are zero.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct OutlineSlot {
    /// `XLASEC`.
    pub x_lower: Vec<f64>,
    /// `ZLASEC`.
    pub z_lower: Vec<f64>,
    /// `XUASEC`.
    pub x_upper: Vec<f64>,
    /// `ZUASEC`.
    pub z_upper: Vec<f64>,
}

/// AVL's outline slots as MAKESURF sees them for each surface, from every
/// surface's section shapes in file order (`shapes[k][isec]`). INPUT keeps
/// the outlines in arrays indexed by the section's place in its surface,
/// shared by all surfaces of the file (they start at zero), and each
/// section overwrites only its own points: a flat section its first 2, any
/// other its resampled count. A later surface's short section therefore
/// still has an earlier surface's longer outline past its own points, which
/// [`surface_thickness_nodes`] reads (AVL's `NSL` quirk, T276).
// Ported from AVL 3.52 ainput.f: INPUT (XLASEC, ZLASEC, XUASEC, ZUASEC per section slot)
pub fn outline_slots(shapes: &[Vec<crate::section::SectionShape>]) -> Vec<Vec<OutlineSlot>> {
    let mut slots: Vec<OutlineSlot> = Vec::new();
    let write = |dst: &mut Vec<f64>, src: &[f64]| {
        if dst.len() < src.len() {
            dst.resize(src.len(), 0.0);
        }
        dst[..src.len()].copy_from_slice(src);
    };
    shapes
        .iter()
        .map(|surface| {
            for (isec, sh) in surface.iter().enumerate() {
                if slots.len() <= isec {
                    slots.resize(isec + 1, OutlineSlot::default());
                }
                let slot = &mut slots[isec];
                write(&mut slot.x_lower, &sh.x_lower);
                write(&mut slot.z_lower, &sh.z_lower);
                write(&mut slot.x_upper, &sh.x_upper);
                write(&mut slot.z_upper, &sh.z_upper);
            }
            slots[..surface.len()].to_vec()
        })
        .collect()
}

/// The thickness nodes of every vortex element of `surface` (AVL's
/// `USE_CPOML` block), per strip in the order of [`surface_strips`]: each
/// edge's leading edge plus the aft chord fraction times the edge's chord in
/// x, and in z the leading edge plus the lower and upper outline (`AKIMA`
/// of `XLASEC`/`ZLASEC` and `XUASEC`/`ZUASEC` at that fraction) times the
/// chord. Both edges of a strip take the outlines of the interval's own
/// sections: the first edge the left section's, the second the right's.
///
/// AVL reads the right section's outline with the LEFT section's point
/// count (`NSL`; amake.f lines 569-572). Where the right section has more
/// points, this takes its first `NSL`, as AVL does. Where it has fewer, AVL
/// reads past them into what that section slot still holds from an earlier
/// surface (zeros past anything ever written), as `slots` gives it
/// ([`outline_slots`]).
///
/// # Errors
/// AVL's stop on the spanwise spacing ([`surface_span_nodes`]).
///
/// # Panics
/// If `shapes` or `slots` has fewer entries than the surface has sections.
// Ported from AVL 3.52 amake.f: MAKESURF (lines 555-578: XYN1, XYN2, ZLON1, ZUPN1, ZLON2, ZUPN2)
pub fn surface_thickness_nodes(
    surface: &Surface,
    shapes: &[crate::section::SectionShape],
    slots: &[OutlineSlot],
) -> Result<Vec<Vec<PanelNodes>>, SpanSpacingStop> {
    use crate::interp::akima;
    let nodes = surface_span_nodes(surface)?;
    let p = Placement::of_surface(surface);
    let secs = SectionInput::of_surface(surface);
    let claf: Vec<f64> = surface.sections.iter().map(Section::claf_used).collect();
    let zero = [0.0; 6];
    let nvc = surface.n_chord.clamp(0, volar_io::avl::CHORD_VORTEX_LIMIT) as usize;
    // The first `n` points of an outline, padded with zeros.
    let take = |v: &[f64], n: usize| {
        let mut out: Vec<f64> = v.iter().copied().take(n).collect();
        out.resize(n, 0.0);
        out
    };
    let mut out = Vec::new();
    for (isec, w) in secs.windows(2).enumerate() {
        let iv = place_interval(&p, &w[0], &w[1]);
        let nsl = shapes[isec].stations();
        let (l, r) = (&slots[isec], &slots[isec + 1]);
        let outline = |s: &OutlineSlot| {
            [
                (take(&s.x_lower, nsl), take(&s.z_lower, nsl)),
                (take(&s.x_upper, nsl), take(&s.z_upper, nsl)),
            ]
        };
        let (ol, or) = (outline(l), outline(r));
        for st in interval_strips(&iv, &nodes, isec) {
            if nvc == 0 {
                out.push(Vec::new());
                continue;
            }
            let clafc = strip_polar(&iv, &st, (claf[isec], claf[isec + 1]), (&zero, &zero)).claf;
            let sp = crate::spacing::cspacer(nvc, surface.c_space, clafc);
            out.push(
                (0..nvc)
                    .map(|i| {
                        let x = sp.edges[i + 1];
                        let z = |o: &[(Vec<f64>, Vec<f64>); 2], le: f64, c: f64| {
                            let zl = akima(&o[0].0, &o[0].1, x).0;
                            let zu = akima(&o[1].0, &o[1].1, x).0;
                            [le + zl * c, le + zu * c]
                        };
                        PanelNodes {
                            xy1: [st.le1.x + x * st.chord1, st.le1.y],
                            xy2: [st.le2.x + x * st.chord2, st.le2.y],
                            z1: z(&ol, st.le1.z, st.chord1),
                            z2: z(&or, st.le2.z, st.chord2),
                        }
                    })
                    .collect(),
            );
        }
    }
    Ok(out)
}

/// The thickness nodes of a surface's `YDUPLICATE` image in the plane
/// `y = y_dup` (as written), in the order of `nodes` (the image strips of
/// [`image_strips`] run the other way across, so each element's edges
/// swap): the first edge takes the second edge's nodes with y mirrored
/// (`-y + 2 y_dup`), and the reverse; the z values swap edges unchanged.
// Ported from AVL 3.52 amake.f: SDUPL (lines 870-880: XYN1, XYN2, ZLON1, ZUPN1, ZLON2, ZUPN2)
pub fn image_thickness_nodes(nodes: &[Vec<PanelNodes>], y_dup: f64) -> Vec<Vec<PanelNodes>> {
    let y_off = 2.0 * y_dup;
    nodes
        .iter()
        .map(|strip| {
            strip
                .iter()
                .map(|p| PanelNodes {
                    xy1: [p.xy2[0], -p.xy2[1] + y_off],
                    xy2: [p.xy1[0], -p.xy1[1] + y_off],
                    z1: p.z2,
                    z2: p.z1,
                })
                .collect()
        })
        .collect()
}

/// One control variable's data on one strip, as `MAKESURF` sets it. All
/// zero where the variable has no `CONTROL` line on both ends of the strip's
/// section interval.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StripControl {
    /// Deflection gain, blended between the interval's two lines (`GAINDA`).
    pub gain: f64,
    /// Chordwise start of the moving part, from the strip's leading edge
    /// (`XLED`): the hinge for a trailing-edge control, 0 for a leading-edge
    /// one.
    pub x_le: f64,
    /// Chordwise end of the moving part (`XTED`): the strip's chord for a
    /// trailing-edge control, the hinge for a leading-edge one.
    pub x_te: f64,
    /// Unit hinge axis (`VHINGE`): the left line's vector times the surface's
    /// `SCALE`, or along the hinge line when that vector is zero.
    pub hinge: Vec3,
    /// A point on the hinge axis (`PHINGE`): the strip's leading edge moved
    /// aft by the hinge distance.
    pub hinge_point: Vec3,
    /// The left line's `SgnDup` (`VREFL`).
    pub reflect: f64,
}

impl StripControl {
    /// No control effect on this strip.
    pub const NONE: StripControl = StripControl {
        gain: 0.0,
        x_le: 0.0,
        x_te: 0.0,
        hinge: Vec3::ZERO,
        hinge_point: Vec3::ZERO,
        reflect: 0.0,
    };
}

/// The control data of one strip: one [`StripControl`] per control variable,
/// and per vortex the deflection factor of each variable (`DCONTROL`: the
/// gain times the fraction of the element on the moving part).
#[derive(Debug, Clone, PartialEq)]
pub struct StripControls {
    /// Per control variable, in AVL's numbering.
    pub controls: Vec<StripControl>,
    /// Per vortex of the strip, then per control variable.
    pub deflection: Vec<Vec<f64>>,
}

/// The control data of every strip of `surface`, in the order of
/// [`surface_strips`]. `slots` gives, per section, the `CONTROL` lines as
/// MAKESURF reads them, each with its control-variable number (AVL's
/// `ICONTD`, from [`crate::input::control_slots`]); `n_controls` is AVL's `NCONTROL`
/// when it builds the surface, the variables declared so far
/// ([`crate::input::control_counts`]). AVL sets no data for later variables
/// on this surface: they keep its arrays' starting zeros (all `+0.0`, also
/// on the image, unlike an undeclared-here variable's, whose image hinge y
/// and deflections are `-0.0`).
///
/// As in AVL, a variable acts on an interval only when both of its sections
/// have a line for it, and the last such line of a section counts. With
/// more than 20 lines in a section (`ICONX`), the slots hold what AVL's
/// do ([`crate::input::control_slots`]).
///
/// # Errors
/// AVL's stop on the spanwise spacing ([`surface_span_nodes`]).
///
/// # Panics
/// If `slots` has fewer entries than the surface has sections.
// Ported from AVL 3.52 amake.f: MAKESURF (lines 300-310 and 393-461: ISCONL, ISCONR, GAINDA, XLED, XTED, VHINGE, VREFL, PHINGE; lines 541-550: DCONTROL)
pub fn surface_controls(
    surface: &Surface,
    slots: &[Vec<Option<crate::input::DeclSlot<volar_io::avl::Control>>>],
    n_controls: usize,
) -> Result<Vec<StripControls>, SpanSpacingStop> {
    let nodes = surface_span_nodes(surface)?;
    let p = Placement::of_surface(surface);
    let secs = SectionInput::of_surface(surface);
    let claf: Vec<f64> = surface.sections.iter().map(Section::claf_used).collect();
    let zero = [0.0; 6];
    let nvc = surface.n_chord.clamp(0, volar_io::avl::CHORD_VORTEX_LIMIT) as usize;
    // ISCONL/ISCONR: the last line of a section for control variable n.
    let line_of = |isec: usize, n: usize| {
        slots[isec]
            .iter()
            .rev()
            .flatten()
            .find(|d| d.number == n)
            .map(|d| &d.line)
    };
    let mut out = Vec::new();
    for (isec, w) in secs.windows(2).enumerate() {
        let iv = place_interval(&p, &w[0], &w[1]);
        let (chordl, chordr) = (iv.left.chord, iv.right.chord);
        for st in interval_strips(&iv, &nodes, isec) {
            let fc = st.frac;
            let controls: Vec<StripControl> = (0..n_controls)
                .map(|n| {
                    let (Some(l), Some(r)) = (line_of(isec, n), line_of(isec + 1, n)) else {
                        return StripControl::NONE;
                    };
                    let gain = l.gain * (1.0 - fc) + r.gain * fc;
                    let xhd = chordl * l.x_hinge * (1.0 - fc) + chordr * r.x_hinge * fc;
                    let (x_le, x_te) = if xhd >= 0.0 {
                        (xhd, st.chord)
                    } else {
                        (0.0, -xhd)
                    };
                    let s = p.scale;
                    let mut vh = [
                        l.hinge_axis[0] * s[0],
                        l.hinge_axis[1] * s[1],
                        l.hinge_axis[2] * s[2],
                    ];
                    let sq = |v: [f64; 3]| v[0] * v[0] + v[1] * v[1] + v[2] * v[2];
                    let mut vsq = sq(vh);
                    if vsq == 0.0 {
                        // Default: along the hinge line. AVL adds the scaled
                        // chords' hinge distances to the leading edges as
                        // written, then scales the sum.
                        let (a, b) = (w[0].le, w[1].le);
                        vh = [
                            (b[0] + (chordr * r.x_hinge).abs() - a[0] - (chordl * l.x_hinge).abs())
                                * s[0],
                            (b[1] - a[1]) * s[1],
                            (b[2] - a[2]) * s[2],
                        ];
                        vsq = sq(vh);
                    }
                    let vmod = vsq.sqrt();
                    let hinge = Vec3::new(vh[0] / vmod, vh[1] / vmod, vh[2] / vmod);
                    let hx = if xhd >= 0.0 {
                        st.le.x + xhd
                    } else {
                        st.le.x - xhd
                    };
                    StripControl {
                        gain,
                        x_le,
                        x_te,
                        hinge,
                        hinge_point: Vec3::new(hx, st.le.y, st.le.z),
                        reflect: l.sgn_dup,
                    }
                })
                .collect();
            let deflection = if nvc == 0 {
                Vec::new()
            } else {
                let clafc =
                    strip_polar(&iv, &st, (claf[isec], claf[isec + 1]), (&zero, &zero)).claf;
                let sp = crate::spacing::cspacer(nvc, surface.c_space, clafc);
                let chordc = st.chord;
                (0..nvc)
                    .map(|i| {
                        let dxoc = sp.edges[i + 1] - sp.edges[i];
                        controls
                            .iter()
                            .map(|c| {
                                // MIN(1, MAX(0, f)). A NaN fraction (a zero
                                // chord) gives 0, as the reference AVL build
                                // does here (scenario c18).
                                let frac = |x: f64| {
                                    let f = (x / chordc - sp.edges[i]) / dxoc;
                                    if f.is_nan() { 0.0 } else { f.clamp(0.0, 1.0) }
                                };
                                c.gain * (frac(c.x_te) - frac(c.x_le))
                            })
                            .collect()
                    })
                    .collect()
            };
            out.push(StripControls {
                controls,
                deflection,
            });
        }
    }
    Ok(out)
}

/// The control data of a surface's `YDUPLICATE` image in the plane
/// `y = y_dup` (as written), in the order of `controls` (the image strips of
/// [`image_strips`] in the same order). Each variable's hinge axis is
/// mirrored (its y component changes sign), its hinge point mirrored, its
/// `SgnDup` kept, and each element's deflection factor becomes
/// `-DCONTROL * SgnDup` (so an aileron with `SgnDup -1` deflects the same way
/// on both sides about the mirrored axis, and a flap with `SgnDup 1` the
/// opposite way, which is the same physical deflection).
///
/// `gain`, `x_le` and `x_te` are not stored by AVL (they are MAKESURF's
/// working values): here the image keeps the moving part's limits and takes
/// the gain `-gain * SgnDup`, so that each deflection factor is still the
/// gain times the element's fraction on the moving part.
// Ported from AVL 3.52 amake.f: SDUPL (lines 814-824: VREFL, VHINGE, PHINGE; lines 862-866: DCONTROL)
pub fn image_controls(controls: &[StripControls], y_dup: f64) -> Vec<StripControls> {
    use crate::vec::{mirror_y, mirror_y_dir};
    controls
        .iter()
        .map(|sc| StripControls {
            controls: sc
                .controls
                .iter()
                .map(|c| StripControl {
                    gain: -c.gain * c.reflect,
                    x_le: c.x_le,
                    x_te: c.x_te,
                    hinge: mirror_y_dir(c.hinge),
                    hinge_point: mirror_y(c.hinge_point, y_dup),
                    reflect: c.reflect,
                })
                .collect(),
            deflection: sc
                .deflection
                .iter()
                .map(|d| {
                    d.iter()
                        .zip(&sc.controls)
                        .map(|(x, c)| -x * c.reflect)
                        .collect()
                })
                .collect(),
        })
        .collect()
}

/// Each strip's incidence sensitivity to the design variables (`AINC_G`,
/// radians per unit variable), in the order of [`surface_strips`].
/// `slots` gives, per section, the `DESIGN` lines as MAKESURF reads them,
/// each with its variable number ([`crate::input::design_slots`], which
/// copies AVL's 20 slots per section); `n_designs` is AVL's `NDESIGN` when
/// it builds the surface ([`crate::input::design_counts`]), the length of
/// each strip's list. An image copies its surface's lists (SDUPL).
///
/// A section's line turns its chord by `weight` degrees per unit variable
/// (the last line of the section for a variable counts); a section without
/// one does not turn. Unlike a control, a variable on one end of an
/// interval only still acts on it, fading to zero at the other end. Each
/// strip's sensitivity is that of `atan2` of its interpolated `chord sin`
/// and `chord cos`.
///
/// # Errors
/// AVL's stop on the spanwise spacing ([`surface_span_nodes`]).
///
/// # Panics
/// If `slots` has fewer entries than the surface has sections.
// Ported from AVL 3.52 amake.f: MAKESURF (lines 312-332: CHSINL_G, CHCOSL_G, CHSINR_G, CHCOSR_G; lines 386-391: AINC_G)
pub fn surface_design_gradients(
    surface: &Surface,
    slots: &[Vec<Option<crate::input::DeclSlot<volar_io::avl::Design>>>],
    n_designs: usize,
) -> Result<Vec<Vec<f64>>, SpanSpacingStop> {
    use crate::placement::DTR;
    let nodes = surface_span_nodes(surface)?;
    let p = Placement::of_surface(surface);
    let secs = SectionInput::of_surface(surface);
    // The last line of section `isec` for variable n: its d(chsin), d(chcos).
    let ends = |isec: usize, n: usize, chsin: f64, chcos: f64| {
        let mut g = (0.0, 0.0);
        for d in slots[isec].iter().flatten() {
            if d.number == n {
                g = (chcos * d.line.weight * DTR, -chsin * d.line.weight * DTR);
            }
        }
        g
    };
    let mut out = Vec::new();
    for (isec, w) in secs.windows(2).enumerate() {
        let iv = place_interval(&p, &w[0], &w[1]);
        let (l, r) = (iv.left, iv.right);
        let gl: Vec<(f64, f64)> = (0..n_designs)
            .map(|n| ends(isec, n, l.chsin, l.chcos))
            .collect();
        let gr: Vec<(f64, f64)> = (0..n_designs)
            .map(|n| ends(isec + 1, n, r.chsin, r.chcos))
            .collect();
        for st in interval_strips(&iv, &nodes, isec) {
            let fc = st.frac;
            let chsin = l.chsin + fc * (r.chsin - l.chsin);
            let chcos = l.chcos + fc * (r.chcos - l.chcos);
            out.push(
                gl.iter()
                    .zip(&gr)
                    .map(|(a, b)| {
                        let chsin_g = (1.0 - fc) * a.0 + fc * b.0;
                        let chcos_g = (1.0 - fc) * a.1 + fc * b.1;
                        (chcos * chsin_g - chsin * chcos_g) / (chsin * chsin + chcos * chcos)
                    })
                    .collect(),
            );
        }
    }
    Ok(out)
}

/// A surface's planform area and mean chord, as `MAKESURF` sets them: the
/// sum of the strips' width times chord (`SSURF`, one side), and that sum
/// over the strips' total width (`CAVESURF`, 0 when the strips have no
/// width). An image gets its surface's values (`SDUPL` copies them).
// Ported from AVL 3.52 amake.f: MAKESURF (lines 586-602: SSURF, CAVESURF)
pub fn surface_area(strips: &[Strip]) -> (f64, f64) {
    let (mut sum, mut wtot) = (0.0, 0.0);
    for s in strips {
        sum += s.width * s.chord;
        wtot += s.width;
    }
    let cave = if wtot == 0.0 { 0.0 } else { sum / wtot };
    (sum, cave)
}

/// One of AVL's surfaces, in AVL's numbering (`ISURF`): a surface of the
/// file, or the `YDUPLICATE` image SDUPL adds right after it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AvlSurface {
    /// The surface of the file it comes from (index into `file.surfaces`).
    pub surface: usize,
    /// Whether this is the surface's image (`IMAGS` -1).
    pub image: bool,
    /// Component index (`LNCOMP`): the `COMPONENT`/`INDEX` value, else the
    /// surface's own AVL number, which counts the images before it; an
    /// image takes its surface's. Every vortex carries it (`LVCOMP`).
    pub component: i32,
    /// The surface sheds a wake (`LFWAKE`; false with `NOWAKE`). Every
    /// vortex carries it as `LVNC` (before `SETUP` changes it).
    pub wake: bool,
    /// The surface sees the free stream's alpha and beta (`LFALBE`; false
    /// with `NOALBE`). Every vortex carries it (`LVALBE`).
    pub albe: bool,
    /// The surface's loads count in the totals (`LFLOAD`; false with
    /// `NOLOAD`).
    pub load: bool,
}

/// AVL's surfaces in its order: each surface of the file, then its image if
/// it has `YDUPLICATE`. A strip's surface number (`LSSURF`) is its surface's
/// position here, from 1.
// Ported from AVL 3.52 ainput.f: INPUT (LNCOMP(ISURF) = ISURF; COMPONENT/INDEX; NOWAKE, NOALBE, NOLOAD)
// Ported from AVL 3.52 amake.f: SDUPL (LNCOMP, LFWAKE, LFALBE, LFLOAD copied to the image)
pub fn avl_surfaces(file: &volar_io::avl::AvlFile) -> Vec<AvlSurface> {
    let mut out: Vec<AvlSurface> = Vec::new();
    for (k, s) in file.surfaces.iter().enumerate() {
        let number = i32::try_from(out.len() + 1).unwrap_or(i32::MAX);
        let real = AvlSurface {
            surface: k,
            image: false,
            component: s.component.unwrap_or(number),
            wake: s.wake,
            albe: s.albe,
            load: s.load,
        };
        out.push(real);
        if s.y_duplicate.is_some() {
            out.push(AvlSurface {
                image: true,
                ..real
            });
        }
    }
    out
}
