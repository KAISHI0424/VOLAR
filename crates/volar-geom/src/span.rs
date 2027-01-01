//! Spanwise layout of a surface's strips, as AVL's `MAKESURF` places them.

use crate::Vec3;
use crate::spacing::spacer;
use volar_io::avl::SPAN_VORTEX_LIMIT;

/// Arc length of each section's leading edge along the surface's trace in
/// the y-z plane, from the first section (`YZLEN`). x does not enter.
// Ported from AVL 3.52 amake.f: MAKESURF (lines 101-107, YZLEN)
pub fn section_arc_lengths(xyzles: &[Vec3]) -> Vec<f64> {
    let mut out = Vec::with_capacity(xyzles.len());
    if xyzles.is_empty() {
        return out;
    }
    out.push(0.0);
    for w in xyzles.windows(2) {
        let dy = w[1].y - w[0].y;
        let dz = w[1].z - w[0].z;
        let last = out[out.len() - 1];
        out.push(last + (dy * dy + dz * dz).sqrt());
    }
    out
}

/// A surface's spanwise nodes, in arc length along the y-z trace.
#[derive(Debug, Clone, PartialEq)]
pub struct SpanNodes {
    /// Strip edges (`YPT`): one more than the strips.
    pub edges: Vec<f64>,
    /// Strip control points (`YCP`): one per strip.
    pub control_points: Vec<f64>,
    /// The edge each section sits on, as an index into `edges`
    /// (`IPTLOC - 1`).
    pub section_edge: Vec<usize>,
}

/// The spanwise nodes when the surface gives no `Nspanwise` (or 0): each
/// interval between sections `i` and `i + 1` gets its own `nspans[i]` strips,
/// spaced by [`spacer`] with `sspaces[i]` over `2 n + 1` points (edges at the
/// odd points, control points at the even ones), from `yzlen[i]` to
/// `yzlen[i + 1]` ([`section_arc_lengths`]). The last section's entries are
/// not used. Each interval starts from the previous section's edge, not from
/// its own arc length: an interval with no strips leaves its next section on
/// the same edge as the one before, and the later strips move in by the
/// skipped interval's length, as in AVL. With a positive sine part in `sspaces[i]`, the
/// interval's last edge falls about 4.5e-11 of its length short of the next
/// section (see [`spacer`]), as in AVL.
///
/// AVL reads a negative `Nspan` too and then writes outside its arrays; VOLAR
/// takes counts as `usize`, and its parser refuses such a surface (T222).
///
/// # Panics
/// If `nspans` or `sspaces` is shorter than `yzlen` minus one.
// Ported from AVL 3.52 amake.f: MAKESURF (lines 112-150, NVS1 = 0)
pub fn span_nodes_by_section(yzlen: &[f64], nspans: &[usize], sspaces: &[f64]) -> SpanNodes {
    by_section(yzlen, nspans, sspaces, false)
}

/// [`span_nodes_by_section`] in separate arrays, or (`overlap`) in AVL's
/// overlapping ones ([`NodeArrays`]).
pub(crate) fn by_section(
    yzlen: &[f64],
    nspans: &[usize],
    sspaces: &[f64],
    overlap: bool,
) -> SpanNodes {
    let nsec = yzlen.len();
    let mut section_edge = Vec::with_capacity(nsec);
    if nsec == 0 {
        return SpanNodes {
            edges: Vec::new(),
            control_points: Vec::new(),
            section_edge,
        };
    }
    let total: usize = nspans[..nsec - 1].iter().sum();
    let mut y = NodeArrays::new(total, overlap);
    *y.ypt(0) = yzlen[0];
    section_edge.push(0);
    let mut nvs = 0;
    for isec in 0..nsec - 1 {
        let dyzlen = yzlen[isec + 1] - yzlen[isec];
        let nvint = nspans[isec];
        if nvint > 0 {
            let fspace = spacer(2 * nvint + 1, sspaces[isec]);
            for n in 1..=nvint {
                let ivs = nvs + n;
                let base = *y.ypt(nvs);
                *y.ycp(ivs - 1) = base + dyzlen * fspace[2 * n - 1];
                let base = *y.ypt(nvs);
                *y.ypt(ivs) = base + dyzlen * fspace[2 * n];
            }
        }
        nvs += nvint;
        section_edge.push(nvs);
    }
    SpanNodes {
        edges: y.edges(),
        control_points: y.control_points(),
        section_edge,
    }
}

/// AVL's `KSMAX`, the size of `MAKESURF`'s `YPT` and `YCP` arrays.
const KSMAX: usize = SPAN_VORTEX_LIMIT as usize;

/// `MAKESURF`'s local arrays `YPT(KSMAX)` (edges) and `YCP(KSMAX)` (control
/// points), in one buffer as gfortran lays them out: `YCP` right after
/// `YPT`. A surface with exactly `KSMAX` = 500 strips writes its last edge
/// to `YPT(501)`, which is `YCP(1)`: AVL's first control point then sits at
/// the tip (found in T221 on `kcmax/s04`, `s05` and `nspan-sum/n01`; AVL
/// stops or caps before more strips). Indices here are 0-based.
///
/// Without `overlap` the two arrays are apart (as in the probes that copy
/// AVL's lines into arrays of their own).
struct NodeArrays {
    buf: Vec<f64>,
    n: usize,
    /// Offset of `YCP(1)` in `buf`.
    ycp: usize,
}

impl NodeArrays {
    fn new(n: usize, overlap: bool) -> Self {
        let ycp = if overlap { KSMAX } else { n + 1 };
        NodeArrays {
            buf: vec![0.0; (ycp + n).max(n + 1)],
            n,
            ycp,
        }
    }

    fn ypt(&mut self, i: usize) -> &mut f64 {
        &mut self.buf[i]
    }

    fn ycp(&mut self, i: usize) -> &mut f64 {
        &mut self.buf[self.ycp + i]
    }

    fn edges(&self) -> Vec<f64> {
        self.buf[..=self.n].to_vec()
    }

    fn control_points(&self) -> Vec<f64> {
        self.buf[self.ycp..self.ycp + self.n].to_vec()
    }
}

/// AVL stops building a surface whose `Nspanwise` is too small for its
/// sections: two neighbouring sections land on the same spanwise node.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SpanSpacingStop {
    /// The section AVL names (1-based, `ISEC`).
    pub section: usize,
}

impl std::fmt::Display for SpanSpacingStop {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "section {}: too few spanwise vortices to place one on each side of it",
            self.section
        )
    }
}

impl std::error::Error for SpanSpacingStop {}

impl SpanSpacingStop {
    /// AVL's two lines for it, `surface` being the surface's name.
    pub fn avl_message(&self, surface: &str) -> String {
        format!(
            "*** Cannot adjust spanwise spacing at section{:>3}, on surface {}\n\
             *** Insufficient number of spanwise vortices to work with",
            self.section,
            surface.trim_end_matches(' ')
        )
    }
}

/// The spanwise nodes when the surface gives `Nspanwise` (`nvs`, not 0):
/// `nvs` strips spaced by [`spacer`] with `sspace` over the whole span
/// `yzlen[0]..yzlen[last]` ([`section_arc_lengths`]), then each interior
/// section is put on its nearest edge (the first one on a tie) and the
/// edges and control points on either side are stretched linearly so that
/// the section's edge lies exactly on it, as AVL "fudges" them so that
/// controls never straddle a strip.
///
/// When two neighbouring sections land on the same edge AVL stops
/// ([`SpanSpacingStop`]); that is always so for a negative `nvs` with 3 or
/// more sections. A negative `nvs` with 2 sections gives no strips (AVL then
/// loads the surface with 0 strips); its `section_edge` is `[0, 0]` here
/// (AVL's `IPTLOC(2)` is `nvs + 1`, which no strip uses).
// Ported from AVL 3.52 amake.f: MAKESURF (lines 152-226, NVS1 not 0)
pub fn span_nodes_uniform(
    yzlen: &[f64],
    nvs: i32,
    sspace: f64,
) -> Result<SpanNodes, SpanSpacingStop> {
    uniform(yzlen, nvs, sspace, false)
}

/// [`span_nodes_uniform`] in separate arrays, or (`overlap`) in AVL's
/// overlapping ones ([`NodeArrays`]).
pub(crate) fn uniform(
    yzlen: &[f64],
    nvs: i32,
    sspace: f64,
    overlap: bool,
) -> Result<SpanNodes, SpanSpacingStop> {
    let nsec = yzlen.len();
    let n = usize::try_from(nvs).unwrap_or(0);
    let mut y = NodeArrays::new(n, overlap);
    if nsec == 0 {
        return Ok(SpanNodes {
            edges: Vec::new(),
            control_points: Vec::new(),
            section_edge: Vec::new(),
        });
    }
    let (y0, span) = (yzlen[0], yzlen[nsec - 1] - yzlen[0]);
    *y.ypt(0) = y0;
    if n > 0 {
        let fspace = spacer(2 * n + 1, sspace);
        for ivs in 1..=n {
            *y.ycp(ivs - 1) = y0 + span * fspace[2 * ivs - 1];
            *y.ypt(ivs) = y0 + span * fspace[2 * ivs];
        }
    }
    // IPTLOC, 1-based as in AVL; NPT = NVS + 1 may be 0 or negative.
    let npt = i64::from(nvs) + 1;
    let mut iptloc = vec![1i64; nsec];
    for isec in 1..nsec.saturating_sub(1) {
        let mut yptloc = 1.0e9;
        for ipt in 1..=npt.max(0) as usize {
            let yptdel = (yzlen[isec] - *y.ypt(ipt - 1)).abs();
            if yptdel < yptloc {
                yptloc = yptdel;
                iptloc[isec] = ipt as i64;
            }
        }
    }
    iptloc[0] = 1;
    iptloc[nsec - 1] = npt;
    // Fudge the nodes onto the interior sections.
    for isec in 1..nsec.saturating_sub(1) {
        for (from, to, left) in [(isec - 1, isec, true), (isec, isec + 1, false)] {
            let (ipt1, ipt2) = (iptloc[from], iptloc[to]);
            if ipt1 == ipt2 {
                return Err(SpanSpacingStop { section: isec + 1 });
            }
            // Both are edges 1..=NPT here: interior ones from the search,
            // the ends 1 and NPT >= 2 (a smaller NPT has stopped above).
            let (i1, i2) = (ipt1 as usize - 1, ipt2 as usize - 1);
            let ypt1 = *y.ypt(i1);
            let ypt2 = *y.ypt(i2);
            let (base, yscale) = if left {
                (
                    yzlen[isec - 1],
                    (yzlen[isec] - yzlen[isec - 1]) / (ypt2 - ypt1),
                )
            } else {
                (yzlen[isec], (ypt2 - yzlen[isec]) / (ypt2 - ypt1))
            };
            for i in i1..i2 {
                let v = y.ypt(i);
                *v = base + yscale * (*v - ypt1);
            }
            for i in i1..i2 {
                let v = y.ycp(i);
                *v = base + yscale * (*v - ypt1);
            }
        }
    }
    let section_edge = iptloc
        .iter()
        .map(|&i| usize::try_from(i - 1).unwrap_or(0))
        .collect();
    Ok(SpanNodes {
        edges: y.edges(),
        control_points: y.control_points(),
        section_edge,
    })
}
