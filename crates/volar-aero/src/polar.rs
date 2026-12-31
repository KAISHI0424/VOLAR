//! Section drag and moment from polar tables (VOLAR's own, not in AVL;
//! improvement plan P3, task T1028).
//!
//! A table is a list of [`PolarSet`]s (one per Reynolds and Mach number,
//! as `volar_io::polar::read_polar_csv` reads them). [`lookup`] gives cd
//! and cm at a section lift coefficient cl: linear in cl within a set,
//! then linear in log(Re) between the two sets of the nearest Reynolds
//! numbers, then linear in Mach between the two nearest Mach numbers.
//! Outside the table each step clamps to its edge and says so in
//! [`Clamped`].

use volar_io::polar::PolarSet;
use volar_math::Portable;

/// Which steps of a [`lookup`] went past the table's edge.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Clamped {
    /// cl outside a set's range (the row of its largest or smallest cl
    /// was used).
    pub cl: bool,
    /// The Reynolds number outside the sets of a Mach number.
    pub reynolds: bool,
    /// The Mach number outside the table's.
    pub mach: bool,
}

impl Clamped {
    /// `true` when any step clamped.
    #[must_use]
    pub fn any(self) -> bool {
        self.cl || self.reynolds || self.mach
    }

    fn or(self, o: Self) -> Self {
        Self {
            cl: self.cl || o.cl,
            reynolds: self.reynolds || o.reynolds,
            mach: self.mach || o.mach,
        }
    }
}

/// The section drag and moment of a [`lookup`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SectionPolar {
    /// Profile drag coefficient.
    pub cd: f64,
    /// Section moment coefficient.
    pub cm: f64,
    /// `dcd/dcl` of the segment used: at an inner row the mean of its two
    /// segments' slopes (the first or last segment's at an end row); 0
    /// when clamped or for a one-row set; blended like `cd` between sets.
    pub dcd_dcl: f64,
    /// `dcm/dcl`, from the same segment as `dcd_dcl`.
    pub dcm_dcl: f64,
    /// What was clamped.
    pub clamped: Clamped,
}

/// How near (relative to the set's largest |cl|, at least 1) a cl must be
/// to an inner row of a polar set for [`set_at_cl`] to give that row's
/// mean slope: round-off, so that a symmetric section at zero lift has
/// no one-sided drag slope (T1158).
pub const ROW_SLOPE_BAND: f64 = 1e-12;

/// cd and cm of one set at `cl`: at a row whose cl equals `cl` that row
/// exactly (the first such row in alpha order); otherwise linear in cl
/// on the first segment (in alpha order) whose ends bracket `cl`;
/// outside the set's cl range the row of its largest (or smallest) cl,
/// clamped. The slopes are the segment's, but at an inner row (or within
/// [`ROW_SLOPE_BAND`] of one) the mean of its two segments' slopes.
///
/// # Panics
/// If the set has no rows.
#[must_use]
pub fn set_at_cl(set: &PolarSet, cl: f64) -> SectionPolar {
    let n = set.cl.len();
    let slope = |k: usize| (set.cd[k + 1] - set.cd[k]) / (set.cl[k + 1] - set.cl[k]);
    let mslope = |k: usize| (set.cm[k + 1] - set.cm[k]) / (set.cl[k + 1] - set.cl[k]);
    // At an inner row the mean of its two segments' slopes (a symmetric
    // section at cl 0 then has no drag slope, T1158); at an end row the
    // one segment's.
    let at_row = |f: &dyn Fn(usize) -> f64, k: usize| {
        if k == 0 {
            f(0)
        } else if k + 1 == n {
            f(k - 1)
        } else {
            0.5 * (f(k - 1) + f(k))
        }
    };
    let row = |k: usize, clamped: bool| SectionPolar {
        cd: set.cd[k],
        cm: set.cm[k],
        dcd_dcl: if clamped || n == 1 {
            0.0
        } else {
            at_row(&slope, k)
        },
        dcm_dcl: if clamped || n == 1 {
            0.0
        } else {
            at_row(&mslope, k)
        },
        clamped: Clamped {
            cl: clamped,
            ..Clamped::default()
        },
    };
    if let Some(k) = set.cl.iter().position(|&c| c == cl) {
        return row(k, false);
    }
    // A cl within round-off of an inner row (a symmetric section's cl at
    // zero sideslip is 1e-17, not 0) takes that row's mean slope; the
    // values stay the segment's.
    let big = set.cl.iter().fold(0.0f64, |m, c| m.max(c.abs()));
    let near = |k: usize| (cl - set.cl[k]).abs() <= ROW_SLOPE_BAND * big.max(1.0);
    for k in 0..n.saturating_sub(1) {
        let (a, b) = (set.cl[k], set.cl[k + 1]);
        if a.min(b) < cl && cl < a.max(b) {
            let t = (cl - a) / (b - a);
            let inner = |j: usize| j > 0 && j + 1 < n && near(j);
            let (dcd_dcl, dcm_dcl) = match (inner(k), inner(k + 1)) {
                (true, _) => (at_row(&slope, k), at_row(&mslope, k)),
                (_, true) => (at_row(&slope, k + 1), at_row(&mslope, k + 1)),
                _ => (slope(k), mslope(k)),
            };
            return SectionPolar {
                cd: set.cd[k] + t * (set.cd[k + 1] - set.cd[k]),
                cm: set.cm[k] + t * (set.cm[k + 1] - set.cm[k]),
                dcd_dcl,
                dcm_dcl,
                clamped: Clamped::default(),
            };
        }
    }
    let pick = |better: fn(f64, f64) -> bool| {
        (0..n).fold(0, |m, k| if better(set.cl[k], set.cl[m]) { k } else { m })
    };
    let k = if cl > set.cl[0] {
        pick(|x, y| x > y)
    } else {
        pick(|x, y| x < y)
    };
    row(k, true)
}

/// Linear interpolation of two lookups with weight `t` on `b`.
fn blend(a: SectionPolar, b: SectionPolar, t: f64) -> SectionPolar {
    SectionPolar {
        cd: a.cd + t * (b.cd - a.cd),
        cm: a.cm + t * (b.cm - a.cm),
        dcd_dcl: a.dcd_dcl + t * (b.dcd_dcl - a.dcd_dcl),
        dcm_dcl: a.dcm_dcl + t * (b.dcm_dcl - a.dcm_dcl),
        clamped: a.clamped.or(b.clamped),
    }
}

/// Where `x` falls among the sorted distinct `keys`: one index (exactly
/// on a key, or clamped past an end) or two with the weight on the
/// second, `f` mapping the variable (log for Reynolds numbers).
pub(crate) fn bracket(keys: &[f64], x: f64, f: fn(f64) -> f64) -> (usize, usize, f64, bool) {
    let last = keys.len() - 1;
    if x.is_nan() || x <= keys[0] {
        return (0, 0, 0.0, x.is_nan() || x < keys[0]);
    }
    if x >= keys[last] {
        return (last, last, 0.0, x > keys[last]);
    }
    let i = keys.partition_point(|&k| k < x);
    if keys[i] == x {
        return (i, i, 0.0, false);
    }
    let t = (f(x) - f(keys[i - 1])) / (f(keys[i]) - f(keys[i - 1]));
    (i - 1, i, t, false)
}

/// cd and cm at section lift coefficient `cl`, Reynolds number
/// `reynolds` and Mach number `mach` from `table`; see the module notes.
/// At a table point (a row's cl, a set's Reynolds and Mach numbers) the
/// row exactly.
///
/// # Panics
/// If `table` is empty or holds a set without rows.
#[must_use]
pub fn lookup(table: &[PolarSet], cl: f64, reynolds: f64, mach: f64) -> SectionPolar {
    let mut machs: Vec<f64> = table.iter().map(|s| s.mach).collect();
    machs.sort_by(f64::total_cmp);
    machs.dedup();
    let at_mach = |m: f64| {
        let mut sets: Vec<&PolarSet> = table.iter().filter(|s| s.mach == m).collect();
        sets.sort_by(|a, b| a.reynolds.total_cmp(&b.reynolds));
        let res: Vec<f64> = sets.iter().map(|s| s.reynolds).collect();
        let (i, j, t, clamped) = bracket(&res, reynolds, Portable::pln);
        let mut out = if i == j {
            set_at_cl(sets[i], cl)
        } else {
            blend(set_at_cl(sets[i], cl), set_at_cl(sets[j], cl), t)
        };
        out.clamped.reynolds |= clamped;
        out
    };
    let (i, j, t, clamped) = bracket(&machs, mach, |x| x);
    let mut out = if i == j {
        at_mach(machs[i])
    } else {
        blend(at_mach(machs[i]), at_mach(machs[j]), t)
    };
    out.clamped.mach |= clamped;
    out
}

/// The International Standard Atmosphere at one altitude.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Atmosphere {
    /// Temperature, K.
    pub temperature: f64,
    /// Pressure, Pa.
    pub pressure: f64,
    /// Density, kg/m^3.
    pub density: f64,
    /// Dynamic viscosity by Sutherland's law, Pa s.
    pub viscosity: f64,
}

impl Atmosphere {
    /// Kinematic viscosity, m^2/s.
    #[must_use]
    pub fn kinematic_viscosity(&self) -> f64 {
        self.viscosity / self.density
    }
}

/// ISA sea-level temperature, K.
pub const ISA_T0: f64 = 288.15;
/// ISA sea-level pressure, Pa.
pub const ISA_P0: f64 = 101_325.0;
/// ISA lapse rate up to 11 km, K/m.
pub const ISA_LAPSE: f64 = 0.0065;
/// ISA gas constant of air, J/(kg K).
pub const ISA_R: f64 = 287.052_87;
/// Standard gravity, m/s^2.
pub const ISA_G0: f64 = 9.806_65;
/// Sutherland's constant for air, kg/(m s K^0.5).
pub const SUTHERLAND_C1: f64 = 1.458e-6;
/// Sutherland's temperature for air, K.
pub const SUTHERLAND_S: f64 = 110.4;

/// The ISA at geopotential altitude `h` metres, for -2 km to 20 km: the
/// troposphere's lapse rate up to 11 km, then the isothermal layer at
/// 216.65 K. `None` outside that range.
#[must_use]
pub fn isa(h: f64) -> Option<Atmosphere> {
    if !(-2000.0..=20_000.0).contains(&h) {
        return None;
    }
    let exponent = ISA_G0 / (ISA_LAPSE * ISA_R);
    let t11 = ISA_T0 - ISA_LAPSE * 11_000.0;
    let (temperature, pressure) = if h <= 11_000.0 {
        let t = ISA_T0 - ISA_LAPSE * h;
        (t, ISA_P0 * (t / ISA_T0).ppowf(exponent))
    } else {
        let p11 = ISA_P0 * (t11 / ISA_T0).ppowf(exponent);
        (t11, p11 * (-ISA_G0 * (h - 11_000.0) / (ISA_R * t11)).pexp())
    };
    Some(Atmosphere {
        temperature,
        pressure,
        density: pressure / (ISA_R * temperature),
        viscosity: SUTHERLAND_C1 * temperature.ppowf(1.5) / (temperature + SUTHERLAND_S),
    })
}

/// Each strip's Reynolds number `V c / nu`: `speed` in m/s, the strip
/// chord in the geometry's units times `unitl` (metres per unit, the
/// mass file's `Lunit`), `nu` from `atmosphere`.
#[must_use]
pub fn strip_reynolds(
    mesh: &volar_geom::mesh::Mesh,
    speed: f64,
    unitl: f64,
    atmosphere: &Atmosphere,
) -> Vec<f64> {
    let nu = atmosphere.kinematic_viscosity();
    mesh.strips
        .iter()
        .map(|s| speed * (s.chord * unitl) / nu)
        .collect()
}

/// A density the ISA does not reach between -2 and 20 km.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DensityOutsideIsa(pub f64);

impl std::fmt::Display for DensityOutsideIsa {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let (lo, hi) = (isa_density(20_000.0), isa_density(-2000.0));
        write!(
            f,
            "density {} kg/m^3 is outside the ISA's {lo:.5} to {hi:.5} (20 km to -2 km)",
            self.0
        )
    }
}

impl std::error::Error for DensityOutsideIsa {}

fn isa_density(h: f64) -> f64 {
    isa(h).map_or(f64::NAN, |a| a.density)
}

/// The ISA altitude (m) whose density is `density`: the inverse of
/// [`isa`]'s density, by bisection to the last bit of the altitude.
///
/// # Errors
/// [`DensityOutsideIsa`] for a density outside -2 to 20 km (or NaN).
pub fn isa_altitude(density: f64) -> Result<f64, DensityOutsideIsa> {
    let (mut lo, mut hi) = (-2000.0f64, 20_000.0f64);
    if !(isa_density(hi)..=isa_density(lo)).contains(&density) {
        return Err(DensityOutsideIsa(density));
    }
    // Density falls with altitude.
    loop {
        let mid = 0.5 * (lo + hi);
        if mid <= lo || mid >= hi {
            break;
        }
        if isa_density(mid) > density {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    let pick = |h: f64| (isa_density(h) - density).abs();
    Ok(if pick(lo) <= pick(hi) { lo } else { hi })
}

/// [`strip_reynolds`] for a run case: its speed `VEE` (m/s) and its
/// density `RHO`, which gives the ISA altitude ([`isa_altitude`]) and so
/// the viscosity.
///
/// # Errors
/// [`DensityOutsideIsa`] when the run case's density is not an ISA one.
pub fn strip_reynolds_for_case(
    mesh: &volar_geom::mesh::Mesh,
    parval: &[f64; volar_dyn::sysmat::ip::TOT],
    unitl: f64,
) -> Result<Vec<f64>, DensityOutsideIsa> {
    use volar_dyn::sysmat::ip;
    let h = isa_altitude(parval[ip::RHO])?;
    let atmosphere = isa(h).ok_or(DensityOutsideIsa(parval[ip::RHO]))?;
    Ok(strip_reynolds(mesh, parval[ip::VEE], unitl, &atmosphere))
}

/// Which polar table each section of each surface uses (VOLAR's own,
/// improvement plan P5): `sections[s][k]` is the index into `tables` of
/// surface `s`'s section `k` (file order, from 0), `None` for no polar.
#[derive(Debug, Clone, PartialEq)]
pub struct SpanPolars {
    /// The polar tables.
    pub tables: Vec<Vec<PolarSet>>,
    /// Per file surface, per section: its table.
    pub sections: Vec<Vec<Option<usize>>>,
    /// VOLAR's own option (T1339): the tables were measured at Mach 0 and
    /// [`strip_lookup`] reads them with the Karman-Tsien rule
    /// ([`crate::compress::lookup_karman_tsien`]) instead of [`lookup`].
    /// `false` when read from a side file.
    pub karman_tsien: bool,
    /// VOLAR's own option (T1354, plan C4): Lock's wave drag added to each
    /// strip's profile drag ([`WaveDrag::add`]); `None` when read from a
    /// side file.
    pub wave_drag: Option<WaveDrag>,
    /// VOLAR's own option (T1455): simple sweep theory carried with the
    /// polars, each strip's cosine of sweep ([`quarter_chord_sweep_cos`],
    /// [`SpanPolars::swept`]). Every lookup made through the polars with a
    /// strip number ([`polar_drag`], [`polar_moment`], the solves and
    /// trims of a [`PolarSetup`]) asks strip `j`'s polar at `cl / c^2`
    /// and its Mach number times `c`, scales cd and cm by `c^2`, and adds
    /// the wave drag at that Mach number, as [`PolarSession::swept`]
    /// does. Not to be combined with [`PolarSetup::swept`] or
    /// [`PolarSession::swept`] (a solve through both panics). `None` when
    /// read from a side file.
    pub sweep_cos: Option<Vec<f64>>,
}

impl SpanPolars {
    /// These polars with simple sweep theory on ([`SpanPolars::sweep_cos`],
    /// each strip's [`quarter_chord_sweep_cos`] from `mesh`), as a side
    /// file's [`SWEPT_KEYWORD`] line asks.
    #[must_use]
    pub fn swept(self, mesh: &volar_geom::mesh::Mesh) -> Self {
        Self {
            sweep_cos: Some(mesh.strips.iter().map(quarter_chord_sweep_cos).collect()),
            ..self
        }
    }

    /// Strip `j`'s Mach number for its lookups: `mach` times its cosine of
    /// sweep with [`SpanPolars::sweep_cos`], `mach` without.
    fn strip_mach(&self, j: usize, mach: f64) -> f64 {
        self.sweep_cos.as_ref().map_or(mach, |c| mach * c[j])
    }

    /// Strip `j`'s lookup at `cl`, Reynolds number `reynolds` and the
    /// free-stream Mach number `mach`, with [`SpanPolars::sweep_cos`] when
    /// set ([`strip_lookup`] otherwise), and the Mach number the lookup
    /// used (for the wave drag).
    fn lookup_strip(
        &self,
        weight: &StripWeight,
        j: usize,
        cl: f64,
        reynolds: f64,
        mach: f64,
    ) -> (Option<SectionPolar>, f64) {
        match &self.sweep_cos {
            Some(c) => {
                let m = self.strip_mach(j, mach);
                let at = |cl: f64| strip_lookup(self, weight, cl, reynolds, m);
                (swept_lookup(at, cl, c[j]), m)
            }
            None => (strip_lookup(self, weight, cl, reynolds, mach), mach),
        }
    }
}

/// Lock's wave drag for a polar solve (T1354, plan C4): each strip's
/// [`crate::compress::lock_wave_drag`] above its Korn critical Mach number
/// at the strip's cl, added to the profile drag the polars give.
#[derive(Debug, Clone, PartialEq)]
pub struct WaveDrag {
    /// Korn's technology factor.
    pub kappa: f64,
    /// Every strip's thickness ratio
    /// ([`crate::compress::strip_thickness_ratios`]).
    pub t_over_c: Vec<f64>,
    /// Every strip's quarter-chord sweep, radians
    /// ([`crate::compress::quarter_chord_sweep`]).
    pub sweep: Vec<f64>,
}

impl WaveDrag {
    /// The wave drag of `mesh`'s strips for `file` (its airfoils read from
    /// the folder `dir`) with technology factor `kappa`.
    ///
    /// # Errors
    /// [`crate::compress::strip_thickness_ratios`]'.
    pub fn new(
        file: &volar_io::avl::AvlFile,
        mesh: &volar_geom::mesh::Mesh,
        dir: &std::path::Path,
        kappa: f64,
    ) -> Result<Self, String> {
        Ok(Self {
            kappa,
            t_over_c: crate::compress::strip_thickness_ratios(file, dir)?,
            sweep: mesh
                .strips
                .iter()
                .map(crate::compress::quarter_chord_sweep)
                .collect(),
        })
    }

    /// Strip `j`'s wave drag at lift coefficient `cl` and Mach number
    /// `mach`, and its slope with `cl`: `20 d^4` and `8 d^3 / cos^3 L`
    /// with `d = M - M_cr` (Korn's `M_cr` falls by `cl / (10 cos^3 L)`);
    /// both 0 at and below `M_cr`.
    ///
    /// # Panics
    /// If the strip `j` is not one of the mesh's.
    #[must_use]
    pub fn at(&self, j: usize, cl: f64, mach: f64) -> (f64, f64) {
        let l = self.sweep[j];
        let mcr = crate::compress::critical_mach(cl, self.t_over_c[j], l, self.kappa);
        if mach > mcr {
            let d = mach - mcr;
            let c = l.pcos();
            (
                crate::compress::lock_wave_drag(mach, mcr),
                8.0 * d.powi(3) / (c * c * c),
            )
        } else {
            (0.0, 0.0)
        }
    }

    /// `p` with strip `j`'s wave drag at `cl` and `mach` added to its cd
    /// and drag slope.
    #[must_use]
    pub fn add(&self, j: usize, cl: f64, mach: f64, mut p: SectionPolar) -> SectionPolar {
        let (cd, slope) = self.at(j, cl, mach);
        p.cd += cd;
        p.dcd_dcl += slope;
        p
    }
}

/// Where a strip sits between its two sections: the left section `section`
/// of file surface `surface` and the next one, with AVL's blending
/// fraction `frac` (`FC`, the control point's spanwise fraction in the
/// interval) that `MAKESURF` uses for the strip's `CDCL` polar.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StripWeight {
    /// The file surface (an image strip has its surface's).
    pub surface: usize,
    /// The section on the strip's left (its interval's first).
    pub section: usize,
    /// The weight of the right section; the left one gets `1 - frac`.
    pub frac: f64,
    /// The strip's own `CDCL` polar (`CLCD(1:6)`, when AVL calls the strip
    /// viscous), blended from the sections' as `MAKESURF` does it: its
    /// profile drag when neither section has a section polar (T2657).
    pub cdcl: Option<[f64; 6]>,
}

/// Where a strip's profile drag comes from when its case has section polars
/// (T2669; [`StripWeight::drag_source`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DragSource {
    /// A section polar of one of its two sections, or of both.
    Polar,
    /// Its own `CDCL` line: neither section has a section polar.
    Cdcl,
    /// Nowhere: neither a section polar nor a `CDCL` (or one whose CL
    /// values are out of order, for which AVL's CDCL returns zeros).
    None,
}

impl StripWeight {
    /// Where [`polar_drag`] takes the strip's profile drag from (T2669).
    ///
    /// # Panics
    /// If the strip names a surface or section that `polars` lacks.
    #[must_use]
    pub fn drag_source(&self, polars: &SpanPolars) -> DragSource {
        let secs = &polars.sections[self.surface];
        if secs[self.section].is_some() || secs[self.section + 1].is_some() {
            DragSource::Polar
        } else if self.cdcl_drag(0.0).is_some() {
            DragSource::Cdcl
        } else {
            DragSource::None
        }
    }

    /// The strip's `CDCL` drag `(cd, dcd/dcl)` at `cl`, for a strip no
    /// section polar covers; `None` without a `CDCL`, or with one whose
    /// CL values are out of order (AVL's CDCL then returns zeros).
    #[must_use]
    pub fn cdcl_drag(&self, cl: f64) -> Option<(f64, f64)> {
        self.cdcl.and_then(|p| crate::cdcl::cdcl(&p, cl).ok())
    }
}

/// Every strip's [`StripWeight`], in the mesh's strip order (each surface,
/// then its `YDUPLICATE` image, whose strips keep their surface's
/// weights as `SDUPL` keeps `CLCD`).
///
/// # Errors
/// AVL's stop on the spanwise spacing, as building the mesh gives it.
pub fn strip_weights(
    file: &volar_io::avl::AvlFile,
) -> Result<Vec<StripWeight>, volar_geom::span::SpanSpacingStop> {
    let mut out = Vec::new();
    let mut last: Vec<StripWeight> = Vec::new();
    for avl in volar_geom::strips::avl_surfaces(file) {
        if !avl.image {
            let surface = &file.surfaces[avl.surface];
            last = volar_geom::strips::surface_strips(surface)?
                .iter()
                .zip(volar_geom::strips::surface_strip_polars(surface)?)
                .map(|(s, p)| StripWeight {
                    surface: avl.surface,
                    section: s.section,
                    frac: s.frac,
                    cdcl: p.viscous.then_some(p.clcd),
                })
                .collect();
        }
        out.extend_from_slice(&last);
    }
    Ok(out)
}

/// The strip's cd and cm at `cl`, Reynolds and Mach number: its two
/// sections' [`lookup`]s blended with AVL's `CDCL` weights,
/// `(1 - frac) left + frac right`, a section without a polar counting
/// as zero drag and moment (as a section without `CDCL` counts in AVL).
/// When both sections use the same table that table's lookup is returned
/// as it is. `None` when neither section has a polar. With
/// [`SpanPolars::karman_tsien`] each section's lookup is
/// [`crate::compress::lookup_karman_tsien`] (T1339).
///
/// # Panics
/// If `weight` names a surface or section that `polars` lacks, or a
/// table is empty.
#[must_use]
pub fn strip_lookup(
    polars: &SpanPolars,
    weight: &StripWeight,
    cl: f64,
    reynolds: f64,
    mach: f64,
) -> Option<SectionPolar> {
    let secs = &polars.sections[weight.surface];
    let (l, r) = (secs[weight.section], secs[weight.section + 1]);
    let at = |k: Option<usize>| {
        k.map(|k| {
            if polars.karman_tsien {
                crate::compress::lookup_karman_tsien(&polars.tables[k], cl, reynolds, mach)
            } else {
                lookup(&polars.tables[k], cl, reynolds, mach)
            }
        })
    };
    if l.is_some() && l == r {
        return at(l);
    }
    let zero = SectionPolar {
        cd: 0.0,
        cm: 0.0,
        dcd_dcl: 0.0,
        dcm_dcl: 0.0,
        clamped: Clamped::default(),
    };
    let (a, b) = match (at(l), at(r)) {
        (None, None) => return None,
        (a, b) => (a.unwrap_or(zero), b.unwrap_or(zero)),
    };
    let fc = weight.frac;
    Some(SectionPolar {
        cd: (1.0 - fc) * a.cd + fc * b.cd,
        cm: (1.0 - fc) * a.cm + fc * b.cm,
        dcd_dcl: (1.0 - fc) * a.dcd_dcl + fc * b.dcd_dcl,
        dcm_dcl: (1.0 - fc) * a.dcm_dcl + fc * b.dcm_dcl,
        clamped: a.clamped.or(b.clamped),
    })
}

use volar_io::polar_side::{FlapLines, SideLine, SideReader};
pub use volar_io::polar_side::{SWEPT_KEYWORD, SideFileError, side_file_swept};

/// Reads a section-polar side file: one `surface, section, file` line
/// per section with a polar (the surface by its `.avl` name, the first
/// surface of that name; the section numbered from 1 in file order; the
/// polar file's path relative to `dir`: a polar CSV, or an XFOIL polar
/// file, told apart by a comma in the first line that is not a comment).
/// Several polar files may be listed, separated by `;` (XFOIL runs at
/// several Reynolds numbers, say): their sets make one table, and two
/// sets of the same Reynolds and Mach number are refused. Lines starting
/// with `#` and blank lines are skipped; a file (or list) named on
/// several lines is read once and shared. A line holding only the
/// keyword [`SWEPT_KEYWORD`] switches on simple sweep theory for the case
/// ([`side_file_swept`] tells; [`PolarSession::for_case`] honours it) and
/// adds no polar. Flap tables are refused:
/// [`crate::side_flaps::read_side_file_with_flaps`] reads them.
///
/// # Errors
/// [`SideFileError`], with the line it stopped on.
pub fn read_side_file(
    text: &str,
    file: &volar_io::avl::AvlFile,
    dir: &std::path::Path,
) -> Result<SpanPolars, SideFileError> {
    read_lines(text, file, dir, FlapLines::Refused).map(|(polars, _)| polars)
}

/// The polars and the flap tables of a side file's lines, up to the first
/// refused one.
pub(crate) fn read_lines(
    text: &str,
    file: &volar_io::avl::AvlFile,
    dir: &std::path::Path,
    flaps: FlapLines,
) -> Result<(SpanPolars, Vec<crate::side_flaps::SideFlap>), SideFileError> {
    let mut reader = SideReader::new(text, file, dir, flaps);
    let count = |s: &volar_io::avl::Surface| vec![None; s.sections.len()];
    let mut sections: Vec<Vec<Option<usize>>> = file.surfaces.iter().map(count).collect();
    let mut tables = Vec::new();
    for (i, l) in text.lines().enumerate() {
        match reader.read(i + 1, l)? {
            None => {}
            Some(SideLine::Section {
                surface,
                section,
                table,
            }) => sections[surface][section] = Some(table),
            Some(SideLine::Flap {
                control,
                deflections,
                polars,
            }) => tables.push(crate::side_flaps::SideFlap {
                control,
                table: crate::decamber::FlapTable::new(deflections, polars)
                    .expect("the reader checked the table"),
            }),
        }
    }
    let polars = SpanPolars {
        sweep_cos: None,
        karman_tsien: false,
        wave_drag: None,
        tables: reader.into_tables(),
        sections,
    };
    Ok((polars, tables))
}

/// A section polar on a surface in the plane of symmetry whose cm is not
/// zero at cl 0 ([`symmetry_plane_warnings`]): such a surface's section
/// moments act about axes in that plane, so they roll and yaw the
/// airplane (T1157).
#[derive(Debug, Clone, PartialEq)]
pub struct SymmetryPlaneWarning {
    /// The surface (from 0).
    pub surface: usize,
    /// Its name.
    pub name: String,
    /// The table (from 0).
    pub table: usize,
    /// The table's cm at cl 0 (its first set, in table order, with a
    /// nonzero one).
    pub cm: f64,
}

impl std::fmt::Display for SymmetryPlaneWarning {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "surface {} lies in the plane of symmetry, but polar table {} has cm {} at cl 0: \
             its section moments roll and yaw the airplane (give it a symmetric polar)",
            self.name.trim(),
            self.table + 1,
            self.cm
        )
    }
}

/// The section polars that would roll and yaw a symmetric airplane: per
/// surface in the plane of symmetry (no `YDUPLICATE`, every section at
/// y 0 after the surface's SCALE and TRANSLATE) and per table its
/// sections use, a warning when one of the table's sets has a nonzero cm
/// at cl 0 ([`set_at_cl`]). In surface order, each table once per
/// surface. Not in AVL (it has no section moments).
#[must_use]
pub fn symmetry_plane_warnings(
    polars: &SpanPolars,
    file: &volar_io::avl::AvlFile,
) -> Vec<SymmetryPlaneWarning> {
    let mut out = Vec::new();
    for (k, surf) in file.surfaces.iter().enumerate() {
        let in_plane = surf.y_duplicate.is_none()
            && surf
                .sections
                .iter()
                .all(|s| s.xle[1] * surf.scale[1] + surf.translate[1] == 0.0);
        if !in_plane {
            continue;
        }
        let Some(sections) = polars.sections.get(k) else {
            continue;
        };
        let mut seen = Vec::new();
        for &t in sections.iter().flatten() {
            if seen.contains(&t) {
                continue;
            }
            seen.push(t);
            let cm = polars.tables[t]
                .iter()
                .map(|set| set_at_cl(set, 0.0).cm)
                .find(|&cm| cm != 0.0);
            if let Some(cm) = cm {
                out.push(SymmetryPlaneWarning {
                    surface: k,
                    name: surf.name.clone(),
                    table: t,
                    cm,
                });
            }
        }
    }
    out
}

/// One section's line of [`polar_summary`].
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct SectionPolarSummary {
    /// The surface's name.
    pub surface: String,
    /// The section, numbered from 1 in file order.
    pub section: usize,
    /// Its table (from 0), `None` for no polar.
    pub table: Option<usize>,
    /// The table's smallest and largest Reynolds number.
    pub reynolds: (f64, f64),
    /// The table's smallest and largest Mach number.
    pub mach: (f64, f64),
    /// The smallest and largest cl of all the table's sets.
    pub cl: (f64, f64),
}

/// The section polars at a glance, for `volar check` and the GUI's tree:
/// per surface (file order) and section, the table it uses and that
/// table's Reynolds, Mach and cl ranges (zeros for a section without a
/// polar). [`polar_summary_text`] prints it.
///
/// # Panics
/// If `polars` does not have `file`'s surfaces and sections, or names a
/// table it lacks.
#[must_use]
pub fn polar_summary(
    polars: &SpanPolars,
    file: &volar_io::avl::AvlFile,
) -> Vec<SectionPolarSummary> {
    let range = |v: &mut dyn Iterator<Item = f64>| {
        v.fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), x| {
            (lo.min(x), hi.max(x))
        })
    };
    let mut out = Vec::new();
    for (s, surface) in file.surfaces.iter().enumerate() {
        assert_eq!(
            polars.sections[s].len(),
            surface.sections.len(),
            "the polars' sections of surface {}",
            s + 1
        );
        for (k, &table) in polars.sections[s].iter().enumerate() {
            let (reynolds, mach, cl) = match table {
                Some(t) => {
                    let sets = &polars.tables[t];
                    (
                        range(&mut sets.iter().map(|p| p.reynolds)),
                        range(&mut sets.iter().map(|p| p.mach)),
                        range(&mut sets.iter().flat_map(|p| p.cl.iter().copied())),
                    )
                }
                None => ((0.0, 0.0), (0.0, 0.0), (0.0, 0.0)),
            };
            out.push(SectionPolarSummary {
                surface: surface.name.clone(),
                section: k + 1,
                table,
                reynolds,
                mach,
                cl,
            });
        }
    }
    out
}

/// [`polar_summary`] as text, one line per section:
/// `Wing  section 1: table 1, Re 5.000e5 to 2.000e6, Mach 0.00 to 0.00, cl -0.320 to 0.950`
/// (tables numbered from 1), or `... section 2: none`; the surface names
/// padded to the longest.
#[must_use]
pub fn polar_summary_text(summary: &[SectionPolarSummary]) -> String {
    let width = summary.iter().map(|s| s.surface.len()).max().unwrap_or(0);
    let mut text = String::new();
    for s in summary {
        let head = format!("{:<width$}  section {}: ", s.surface, s.section);
        let body = match s.table {
            None => "none".to_string(),
            Some(t) => format!(
                "table {}, Re {:.3e} to {:.3e}, Mach {:.2} to {:.2}, cl {:.3} to {:.3}",
                t + 1,
                s.reynolds.0,
                s.reynolds.1,
                s.mach.0,
                s.mach.1,
                s.cl.0,
                s.cl.1
            ),
        };
        text.push_str(&head);
        text.push_str(&body);
        text.push('\n');
    }
    text
}

/// Why [`strip_polars`] gave no polars.
#[derive(Debug, Clone, PartialEq)]
pub enum StripPolarsError {
    /// Not one solution per state, or not one Reynolds number per strip.
    Counts {
        /// The states.
        points: usize,
        /// The solutions.
        solutions: usize,
        /// The Reynolds numbers.
        reynolds: usize,
        /// The mesh's strips.
        strips: usize,
    },
    /// No states.
    Empty,
    /// State `index`'s alpha is not above the one before.
    AlphaNotIncreasing {
        /// The state (from 0).
        index: usize,
    },
    /// State `index` has another Mach number than the first.
    Mach {
        /// The state (from 0).
        index: usize,
    },
}

impl std::fmt::Display for StripPolarsError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Counts {
                points,
                solutions,
                reynolds,
                strips,
            } => write!(
                f,
                "{points} states, {solutions} solutions, {reynolds} Reynolds numbers for {strips} strips: give one solution per state and one Reynolds number per strip"
            ),
            Self::Empty => write!(f, "no states"),
            Self::AlphaNotIncreasing { index } => write!(
                f,
                "state {}: alpha must increase from state to state",
                index + 1
            ),
            Self::Mach { index } => write!(
                f,
                "state {}: the Mach number differs from the first state's",
                index + 1
            ),
        }
    }
}

impl std::error::Error for StripPolarsError {}

/// Each strip's polar over a VOLAR alpha sweep, for plotting section
/// polars: strip `j`'s [`PolarSet`] at Reynolds number `reynolds[j]` and
/// the states' Mach number, one row per state with its alpha in degrees
/// and the strip's cl, cd and c/4 moment in its own axes (the values of
/// [`crate::outsurf::strip_force_blocks`], AVL's `FS` listing). Write a
/// strip's set with [`volar_io::polar::write_polar_csv`] (one strip per
/// file: two strips of one Reynolds number would merge in one file).
///
/// # Errors
/// [`StripPolarsError`]: the counts, no states, alphas that do not
/// increase, or Mach numbers that differ.
pub fn strip_polars(
    mesh: &volar_geom::mesh::Mesh,
    points: &[crate::exec::OperatingPoint],
    solutions: &[crate::exec::Solution],
    reynolds: &[f64],
) -> Result<Vec<PolarSet>, StripPolarsError> {
    let n = mesh.strips.len();
    if points.len() != solutions.len() || reynolds.len() != n {
        return Err(StripPolarsError::Counts {
            points: points.len(),
            solutions: solutions.len(),
            reynolds: reynolds.len(),
            strips: n,
        });
    }
    let Some(first) = points.first() else {
        return Err(StripPolarsError::Empty);
    };
    for (i, w) in points.windows(2).enumerate() {
        if w[1].alpha.partial_cmp(&w[0].alpha) != Some(std::cmp::Ordering::Greater) {
            return Err(StripPolarsError::AlphaNotIncreasing { index: i + 1 });
        }
        if w[1].mach.to_bits() != first.mach.to_bits() {
            return Err(StripPolarsError::Mach { index: i + 1 });
        }
    }
    let mut sets: Vec<PolarSet> = reynolds
        .iter()
        .map(|&re| PolarSet {
            reynolds: re,
            mach: first.mach,
            alpha: Vec::with_capacity(points.len()),
            cl: Vec::with_capacity(points.len()),
            cd: Vec::with_capacity(points.len()),
            cm: Vec::with_capacity(points.len()),
        })
        .collect();
    for (point, solution) in points.iter().zip(solutions) {
        let blocks = crate::outsurf::strip_force_blocks(mesh, solution, point.xyz_ref, 1.0);
        let starts = blocks.iter().map(|b| b.first_strip - 1);
        for (start, b) in starts.zip(&blocks) {
            for (k, r) in b.strips.iter().enumerate() {
                let set = &mut sets[start + k];
                set.alpha.push(point.alpha.to_degrees());
                set.cl.push(r.cl);
                set.cd.push(r.cd);
                set.cm.push(r.cm_c4);
            }
        }
    }
    Ok(sets)
}

/// The header of [`strip_polars_csv`].
pub const STRIP_POLARS_HEADER: &str = "strip,re,mach,alpha,cl,cd,cm,table_cd,table_cm";

/// Why [`strip_polars_csv`] or [`read_strip_polars_csv`] failed. Line
/// numbers count from 1.
#[derive(Debug, Clone, PartialEq)]
pub enum StripPolarsCsvError {
    /// Not one table entry per strip set.
    Counts {
        /// The sets.
        sets: usize,
        /// The table entries.
        tables: usize,
    },
    /// A strip whose set and table rows (or set columns) differ in length.
    Rows {
        /// The strip (from 1).
        strip: usize,
    },
    /// The first line is not [`STRIP_POLARS_HEADER`].
    Header,
    /// A line that does not read: field count, a number, a strip number
    /// that is not the line before's or the next, another Reynolds or
    /// Mach number within a strip, or table columns that are not both
    /// empty or both numbers as on the strip's first line.
    Line {
        /// The line.
        line: usize,
    },
}

impl std::fmt::Display for StripPolarsCsvError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Counts { sets, tables } => {
                write!(f, "{tables} table entries for {sets} strip polars")
            }
            Self::Rows { strip } => write!(f, "strip {strip}: the rows differ in length"),
            Self::Header => write!(f, "line 1: expected the header {STRIP_POLARS_HEADER}"),
            Self::Line { line } => write!(f, "line {line}: not a strip polar row"),
        }
    }
}

impl std::error::Error for StripPolarsCsvError {}

/// Strip polars and their section lookups in one CSV for the GUI and
/// spreadsheets: [`STRIP_POLARS_HEADER`], then per strip (numbered from
/// one) and row its Reynolds and Mach number, alpha, cl, cd, cm and the
/// table's cd and cm at that cl (empty for a strip without a polar), as
/// [`PolarSession::strip_polars`] and
/// [`PolarSession::strip_polar_with_table`] give them. Numbers are
/// written in Rust's shortest form that reads back exactly.
///
/// # Errors
/// [`StripPolarsCsvError::Counts`] or [`StripPolarsCsvError::Rows`] when
/// the lengths do not fit.
pub fn strip_polars_csv(
    sets: &[PolarSet],
    tables: &[Option<Vec<(f64, f64)>>],
) -> Result<String, StripPolarsCsvError> {
    if sets.len() != tables.len() {
        return Err(StripPolarsCsvError::Counts {
            sets: sets.len(),
            tables: tables.len(),
        });
    }
    use volar_io::text::csv_number;
    let mut text = String::from(STRIP_POLARS_HEADER);
    text.push('\n');
    for (j, (set, table)) in sets.iter().zip(tables).enumerate() {
        let n = set.alpha.len();
        if set.cl.len() != n
            || set.cd.len() != n
            || set.cm.len() != n
            || table.as_ref().is_some_and(|t| t.len() != n)
        {
            return Err(StripPolarsCsvError::Rows { strip: j + 1 });
        }
        for k in 0..n {
            let (tcd, tcm) = table.as_ref().map_or((String::new(), String::new()), |t| {
                (csv_number(t[k].0), csv_number(t[k].1))
            });
            text.push_str(&format!(
                "{},{},{},{},{},{},{},{tcd},{tcm}\n",
                j + 1,
                set.reynolds,
                set.mach,
                csv_number(set.alpha[k]),
                csv_number(set.cl[k]),
                csv_number(set.cd[k]),
                csv_number(set.cm[k])
            ));
        }
    }
    Ok(text)
}

/// Why [`PolarSession::strip_polars_csv_for`] wrote nothing.
#[derive(Debug, Clone, PartialEq)]
pub enum StripPolarsForError {
    /// A state that did not solve.
    State {
        /// The state (from 0).
        index: usize,
        /// The solver's error.
        error: PolarSolveError,
    },
    /// [`strip_polars`]'s refusal.
    Polars(StripPolarsError),
}

impl std::fmt::Display for StripPolarsForError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::State { index, error } => write!(f, "state {}: {error}", index + 1),
            Self::Polars(e) => e.fmt(f),
        }
    }
}

impl std::error::Error for StripPolarsForError {}

/// Strip polars and table lookups as [`read_strip_polars_csv`] gives them.
pub type StripPolarsTable = (Vec<PolarSet>, Vec<Option<Vec<(f64, f64)>>>);

/// Reads [`strip_polars_csv`]'s text back (bit for bit).
///
/// # Errors
/// [`StripPolarsCsvError::Header`] or [`StripPolarsCsvError::Line`].
pub fn read_strip_polars_csv(text: &str) -> Result<StripPolarsTable, StripPolarsCsvError> {
    let mut lines = text.lines();
    if lines.next() != Some(STRIP_POLARS_HEADER) {
        return Err(StripPolarsCsvError::Header);
    }
    let mut sets: Vec<PolarSet> = Vec::new();
    let mut tables: Vec<Option<Vec<(f64, f64)>>> = Vec::new();
    for (i, l) in lines.enumerate() {
        let line = i + 2;
        let bad = StripPolarsCsvError::Line { line };
        let f: Vec<&str> = l.split(',').collect();
        if f.len() != 9 {
            return Err(bad);
        }
        let num = |s: &str| s.parse::<f64>().map_err(|_| bad.clone());
        let strip = f[0].parse::<usize>().map_err(|_| bad.clone())?;
        let v = [
            num(f[1])?,
            num(f[2])?,
            num(f[3])?,
            num(f[4])?,
            num(f[5])?,
            num(f[6])?,
        ];
        let table = match (f[7].is_empty(), f[8].is_empty()) {
            (true, true) => None,
            (false, false) => Some((num(f[7])?, num(f[8])?)),
            _ => return Err(bad),
        };
        if strip == sets.len() + 1 {
            sets.push(PolarSet {
                reynolds: v[0],
                mach: v[1],
                alpha: Vec::new(),
                cl: Vec::new(),
                cd: Vec::new(),
                cm: Vec::new(),
            });
            tables.push(table.map(|_| Vec::new()));
        } else if strip != sets.len() || strip == 0 {
            return Err(bad);
        }
        let set = sets.last_mut().ok_or(bad.clone())?;
        if set.reynolds.to_bits() != v[0].to_bits() || set.mach.to_bits() != v[1].to_bits() {
            return Err(bad);
        }
        match (tables.last_mut().ok_or(bad.clone())?, table) {
            (Some(t), Some(row)) => t.push(row),
            (None, None) => {}
            _ => return Err(bad),
        }
        set.alpha.push(v[2]);
        set.cl.push(v[3]);
        set.cd.push(v[4]);
        set.cm.push(v[5]);
    }
    Ok((sets, tables))
}

/// Why [`write_side_file`] could not write a side file that reads back
/// as the given polars.
#[derive(Debug, Clone, PartialEq)]
pub enum SideFileWriteError {
    /// Not one file name per table.
    Names {
        /// The tables.
        tables: usize,
        /// The names given.
        names: usize,
    },
    /// A table's file name is empty, has a `,` or `;`, starts with `#`
    /// or has spaces at either end, or names an earlier table's file.
    FileName {
        /// The table (from 0).
        table: usize,
    },
    /// A section refers to a table that does not exist.
    Table {
        /// The file surface (from 0).
        surface: usize,
        /// The section (from 0).
        section: usize,
    },
    /// The section counts differ from the `.avl` file's.
    Sections,
    /// A surface with a polar whose name the reader would not find: an
    /// earlier surface has the same name, or the name is empty, has a
    /// `,`, starts with `#` or has spaces at either end.
    Surface {
        /// The file surface (from 0).
        surface: usize,
    },
}

impl std::fmt::Display for SideFileWriteError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Names { tables, names } => {
                write!(f, "{names} file names for {tables} polar tables")
            }
            Self::FileName { table } => write!(
                f,
                "polar table {}: the file name cannot be written in a side file",
                table + 1
            ),
            Self::Table { surface, section } => write!(
                f,
                "surface {} section {}: no such polar table",
                surface + 1,
                section + 1
            ),
            Self::Sections => write!(f, "the sections do not match the .avl file's"),
            Self::Surface { surface } => write!(
                f,
                "surface {}: its name cannot be found again in a side file",
                surface + 1
            ),
        }
    }
}

impl std::error::Error for SideFileWriteError {}

/// Writes span polars as a side file for [`read_side_file`]: one
/// `surface, section, file` line per section with a polar, in surface
/// and section order, table `t` named `names[t]` (the caller writes the
/// tables, with [`volar_io::polar::write_polar_csv`] say). Sections
/// without a polar get no line. Reading the text back (with the tables
/// at those names) gives the polars again when their tables are in the
/// order the sections first use them, as [`read_side_file`] builds them,
/// and every table is used.
///
/// # Errors
/// [`SideFileWriteError`] for polars that could not read back: names,
/// tables or sections that do not fit, or a surface name the reader
/// would not find.
pub fn write_side_file(
    polars: &SpanPolars,
    file: &volar_io::avl::AvlFile,
    names: &[&str],
) -> Result<String, SideFileWriteError> {
    write_side_file_with_sweep(polars, file, names, false)
}

/// [`write_side_file`] that starts the text with the [`SWEPT_KEYWORD`]
/// line when `swept` holds, so the case reads back with simple sweep
/// theory on; without it the text is [`write_side_file`]'s.
///
/// # Errors
/// As [`write_side_file`].
pub fn write_side_file_with_sweep(
    polars: &SpanPolars,
    file: &volar_io::avl::AvlFile,
    names: &[&str],
    swept: bool,
) -> Result<String, SideFileWriteError> {
    if names.len() != polars.tables.len() {
        return Err(SideFileWriteError::Names {
            tables: polars.tables.len(),
            names: names.len(),
        });
    }
    let plain = |n: &str| !n.is_empty() && n.trim() == n && !n.starts_with('#') && !n.contains(',');
    for (t, n) in names.iter().enumerate() {
        if !plain(n) || n.contains(';') || names[..t].contains(n) {
            return Err(SideFileWriteError::FileName { table: t });
        }
    }
    if polars.sections.len() != file.surfaces.len()
        || polars
            .sections
            .iter()
            .zip(&file.surfaces)
            .any(|(p, s)| p.len() != s.sections.len())
    {
        return Err(SideFileWriteError::Sections);
    }
    let mut text = String::new();
    if swept {
        text.push_str(SWEPT_KEYWORD);
        text.push('\n');
    }
    for (s, sections) in polars.sections.iter().enumerate() {
        if sections.iter().all(Option::is_none) {
            continue;
        }
        let name = &file.surfaces[s].name;
        if !plain(name) || file.surfaces[..s].iter().any(|o| o.name == *name) {
            return Err(SideFileWriteError::Surface { surface: s });
        }
        for (k, table) in sections.iter().enumerate() {
            let Some(t) = *table else { continue };
            let file_name = names.get(t).ok_or(SideFileWriteError::Table {
                surface: s,
                section: k,
            })?;
            text.push_str(&format!("{name}, {}, {file_name}\n", k + 1));
        }
    }
    Ok(text)
}

/// The strips' profile drag for [`crate::exec::Prepared::solve_with_polars`]
/// from span polars: strip `j`'s [`strip_lookup`] at its Reynolds number
/// `reynolds[j]` and Mach number `mach`, as `(cd, dcd/dcl)`. A strip whose
/// sections have no polar keeps its `CDCL` ([`StripWeight::cdcl_drag`],
/// T2657), `None` when it has none.
///
/// # Panics
/// (When called) if `weights` or `reynolds` lack strip `j`.
pub fn polar_drag<'a>(
    polars: &'a SpanPolars,
    weights: &'a [StripWeight],
    reynolds: &'a [f64],
    mach: f64,
) -> impl Fn(usize, f64) -> Option<(f64, f64)> + 'a {
    move |j, cl| {
        let (p, mach) = polars.lookup_strip(&weights[j], j, cl, reynolds[j], mach);
        p.map(|p| match &polars.wave_drag {
            Some(w) => w.add(j, cl, mach, p),
            None => p,
        })
        .map(|p| (p.cd, p.dcd_dcl))
        .or_else(|| weights[j].cdcl_drag(cl))
    }
}

/// The strips' section moments for
/// [`crate::exec::Prepared::solve_with_polar_moments`]: as [`polar_drag`],
/// giving `(cm, dcm/dcl)`.
///
/// # Panics
/// (When called) if `weights` or `reynolds` lack strip `j`.
pub fn polar_moment<'a>(
    polars: &'a SpanPolars,
    weights: &'a [StripWeight],
    reynolds: &'a [f64],
    mach: f64,
) -> impl Fn(usize, f64) -> Option<(f64, f64)> + 'a {
    move |j, cl| {
        polars
            .lookup_strip(&weights[j], j, cl, reynolds[j], mach)
            .0
            .map(|p| (p.cm, p.dcm_dcl))
    }
}

/// A side file that could not be read, with its path.
#[derive(Debug, Clone, PartialEq)]
pub struct CasePolarsError {
    /// The side file.
    pub path: std::path::PathBuf,
    /// What went wrong: the reader's error, or `None` when the file
    /// exists but could not be read as text (`message` says why).
    pub error: Option<SideFileError>,
    /// The system's message when the file could not be read.
    pub message: String,
}

impl std::fmt::Display for CasePolarsError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match &self.error {
            Some(e) => write!(f, "{}: {e}", self.path.display()),
            None => write!(f, "{}: {}", self.path.display(), self.message),
        }
    }
}

impl std::error::Error for CasePolarsError {}

/// The section polars of a case: its side file `<name>.polars` beside the
/// `.avl` file (named as [`volar_io::case::companion_path`] names the mass
/// and run files), read with [`read_side_file`] relative to its folder;
/// `None` when there is no such file.
///
/// # Errors
/// [`CasePolarsError`], naming the side file.
pub fn case_polars(case: &volar_io::case::Case) -> Result<Option<SpanPolars>, CasePolarsError> {
    let path = volar_io::case::companion_path(&case.avl_path, "polars");
    if !path.is_file() {
        return Ok(None);
    }
    side_file_polars(case, &path).map(Some)
}

/// The section polars of a case from the side file at `path`, relative to its
/// folder.
///
/// # Errors
/// [`CasePolarsError`], naming the side file, also when there is none.
pub fn side_file_polars(
    case: &volar_io::case::Case,
    path: &std::path::Path,
) -> Result<SpanPolars, CasePolarsError> {
    let fail = |error: Option<SideFileError>, message: String| CasePolarsError {
        path: path.to_path_buf(),
        error,
        message,
    };
    let text = volar_io::text::read_polar_text(path).map_err(|e| fail(None, e.to_string()))?;
    let dir = path.parent().unwrap_or_else(|| std::path::Path::new(""));
    read_side_file(&text, &case.avl, dir).map_err(|e| fail(Some(e), String::new()))
}

/// Whether `case`'s side file switches on simple sweep theory
/// ([`side_file_swept`]); `false` without a side file.
///
/// # Errors
/// [`CasePolarsError`] when the side file exists but cannot be read as
/// text.
pub fn case_polars_swept(case: &volar_io::case::Case) -> Result<bool, CasePolarsError> {
    let path = volar_io::case::companion_path(&case.avl_path, "polars");
    if !path.is_file() {
        return Ok(false);
    }
    let text = volar_io::text::read_polar_text(&path).map_err(|e| CasePolarsError {
        path: path.clone(),
        error: None,
        message: e.to_string(),
    })?;
    Ok(side_file_swept(&text))
}

/// Why [`save_case_polars`] saved nothing (or, for [`Self::Io`], stopped
/// part way).
#[derive(Debug)]
pub enum SaveCasePolarsError {
    /// The polars cannot be written as a side file.
    Write(SideFileWriteError),
    /// A table's file name has a folder part (`/` or `\`, or is `.` or
    /// `..`): tables are saved beside the side file.
    Folder {
        /// The table (from 0).
        table: usize,
        /// The name.
        name: String,
    },
    /// A table's file would replace the case's `.avl`, mass, run or side
    /// file.
    CaseFile {
        /// The table (from 0).
        table: usize,
        /// The name.
        name: String,
    },
    /// A file could not be written.
    Io {
        /// The file.
        path: std::path::PathBuf,
        /// The system's message.
        message: String,
    },
}

impl std::fmt::Display for SaveCasePolarsError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Write(e) => e.fmt(f),
            Self::Folder { table, name } => write!(
                f,
                "polar table {}: {name} has a folder part: give a plain file name",
                table + 1
            ),
            Self::CaseFile { table, name } => write!(
                f,
                "polar table {}: {name} would replace one of the case's own files",
                table + 1
            ),
            Self::Io { path, message } => write!(f, "{}: {message}", path.display()),
        }
    }
}

impl std::error::Error for SaveCasePolarsError {}

/// Saves a case's polars: the side file `<name>.polars` beside the `.avl`
/// file ([`write_side_file`], replacing any) and table `t` as a polar CSV
/// ([`volar_io::polar::write_polar_csv`]) named `names[t]` in that folder,
/// so that [`case_polars`] reads them back.
///
/// # Errors
/// [`SaveCasePolarsError`]; every refusal comes before anything is
/// written, only [`SaveCasePolarsError::Io`] can leave some files saved.
pub fn save_case_polars(
    case: &volar_io::case::Case,
    polars: &SpanPolars,
    names: &[&str],
) -> Result<(), SaveCasePolarsError> {
    save_case_polars_with_sweep(case, polars, names, false)
}

/// [`save_case_polars`] whose side file holds the [`SWEPT_KEYWORD`] line
/// when `swept` holds ([`write_side_file_with_sweep`]), so
/// [`PolarSession::for_case`] builds a swept session for the saved case.
///
/// # Errors
/// As [`save_case_polars`].
pub fn save_case_polars_with_sweep(
    case: &volar_io::case::Case,
    polars: &SpanPolars,
    names: &[&str],
    swept: bool,
) -> Result<(), SaveCasePolarsError> {
    let text = write_side_file_with_sweep(polars, &case.avl, names, swept)
        .map_err(SaveCasePolarsError::Write)?;
    let side = volar_io::case::companion_path(&case.avl_path, "polars");
    let dir = side.parent().unwrap_or_else(|| std::path::Path::new(""));
    let own = [&case.avl_path, &case.mass_path, &case.run_path, &side];
    let mut paths = Vec::with_capacity(names.len());
    for (t, name) in names.iter().enumerate() {
        if name.contains(['/', '\\']) || *name == "." || *name == ".." {
            return Err(SaveCasePolarsError::Folder {
                table: t,
                name: (*name).to_string(),
            });
        }
        let path = dir.join(name);
        if own.iter().any(|p| **p == path) {
            return Err(SaveCasePolarsError::CaseFile {
                table: t,
                name: (*name).to_string(),
            });
        }
        paths.push(path);
    }
    let write = |path: &std::path::Path, text: &str| {
        std::fs::write(path, text).map_err(|e| SaveCasePolarsError::Io {
            path: path.to_path_buf(),
            message: e.to_string(),
        })
    };
    for (path, table) in paths.iter().zip(&polars.tables) {
        write(path, &volar_io::polar::write_polar_csv(table))?;
    }
    write(&side, &text)
}

/// Why [`solve_with_span_polars`] gave no solution.
#[derive(Debug, Clone, PartialEq)]
pub enum PolarSolveError {
    /// AVL's stop on the spanwise spacing, from the strips' weights.
    Spacing(volar_geom::span::SpanSpacingStop),
    /// The solve itself.
    Solve(crate::exec::SolveError),
    /// `reynolds` does not hold one number per strip of the mesh.
    StripCount {
        /// The mesh's strips.
        strips: usize,
        /// The Reynolds numbers given.
        reynolds: usize,
    },
    /// The strip conditions' Mach list does not hold one number per strip.
    MachCount {
        /// The mesh's strips.
        strips: usize,
        /// The Mach numbers given.
        mach: usize,
    },
    /// The polars' or setup's sweep cosines ([`SpanPolars::sweep_cos`],
    /// [`PolarSetup::sweep_cos`]) are not one per strip of the mesh: they
    /// were built on another mesh (T1465).
    SweepCount {
        /// The mesh's strips.
        strips: usize,
        /// The sweep cosines.
        cosines: usize,
    },
}

/// [`PolarSolveError::SweepCount`] unless every sweep cosine list given
/// holds one cosine per strip (`n`).
fn check_sweep(n: usize, lists: [Option<&Vec<f64>>; 2]) -> Result<(), PolarSolveError> {
    match lists.into_iter().flatten().find(|c| c.len() != n) {
        Some(c) => Err(PolarSolveError::SweepCount {
            strips: n,
            cosines: c.len(),
        }),
        None => Ok(()),
    }
}

impl std::fmt::Display for PolarSolveError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Spacing(e) => {
                write!(f, "cannot adjust spanwise spacing at section {}", e.section)
            }
            Self::Solve(e) => write!(f, "{e}"),
            Self::StripCount { strips, reynolds } => write!(
                f,
                "{reynolds} Reynolds numbers for {strips} strips: give one per strip"
            ),
            Self::MachCount { strips, mach } => write!(
                f,
                "{mach} Mach numbers for {strips} strips: give one per strip"
            ),
            Self::SweepCount { strips, cosines } => write!(
                f,
                "{cosines} sweep cosines for {strips} strips: the polars were swept on another mesh"
            ),
        }
    }
}

impl std::error::Error for PolarSolveError {}

/// A solve with span polars in one call (VOLAR's own, improvement plan
/// P5-P7): each strip's profile drag ([`polar_drag`]) and section moment
/// ([`polar_moment`]) at its Reynolds number `reynolds[j]` (for a run case,
/// [`strip_reynolds_for_case`]) and the point's Mach number, through
/// [`crate::exec::Prepared::solve_with_polar_moments`]. With `polars`
/// `None` this is [`crate::exec::Prepared::solve`] (bit for bit) and
/// `reynolds` is not used.
///
/// # Errors
/// [`PolarSolveError`]: the spacing stop, a Reynolds list of the wrong
/// length, or the solve's own error.
pub fn solve_with_span_polars(
    prepared: &crate::exec::Prepared,
    file: &volar_io::avl::AvlFile,
    mesh: &volar_geom::mesh::Mesh,
    point: &crate::exec::OperatingPoint,
    deldes: &[f64],
    polars: Option<&SpanPolars>,
    reynolds: &[f64],
) -> Result<crate::exec::Solution, PolarSolveError> {
    let Some(polars) = polars else {
        return prepared
            .solve(file, mesh, point, deldes)
            .map_err(PolarSolveError::Solve);
    };
    if reynolds.len() != mesh.strips.len() {
        return Err(PolarSolveError::StripCount {
            strips: mesh.strips.len(),
            reynolds: reynolds.len(),
        });
    }
    check_sweep(mesh.strips.len(), [polars.sweep_cos.as_ref(), None])?;
    let setup = PolarSetup::new(polars, file).map_err(PolarSolveError::Spacing)?;
    solve_with_polar_setup(prepared, file, mesh, point, deldes, Some(&setup), reynolds)
}

/// Section polars ready for many solves of one configuration: the polars
/// and every strip's [`StripWeight`], built once ([`strip_weights`]).
#[derive(Debug, Clone, PartialEq)]
pub struct PolarSetup<'a> {
    /// The polars.
    pub polars: &'a SpanPolars,
    /// Every strip's weights, in the mesh's strip order.
    pub weights: Vec<StripWeight>,
    /// Simple sweep theory (VOLAR's option, `None` by default): each
    /// strip's cosine of sweep `c`; the polar is asked at `cl / c^2` and
    /// the cd and cm it gives are scaled by `c^2` back to the strip's
    /// free-stream dynamic pressure (the slopes `dcd/dcl` and `dcm/dcl`
    /// are unchanged by the two scalings). See [`PolarSetup::swept`].
    /// A solve or trim through the setup panics when it does not hold
    /// one cosine per strip.
    pub sweep_cos: Option<Vec<f64>>,
}

impl<'a> PolarSetup<'a> {
    /// The setup of `polars` on the configuration `file`.
    ///
    /// # Errors
    /// AVL's stop on the spanwise spacing ([`strip_weights`]).
    pub fn new(
        polars: &'a SpanPolars,
        file: &volar_io::avl::AvlFile,
    ) -> Result<Self, volar_geom::span::SpanSpacingStop> {
        Ok(Self {
            polars,
            weights: strip_weights(file)?,
            sweep_cos: None,
        })
    }

    /// This setup with simple sweep theory on ([`PolarSetup::sweep_cos`]),
    /// each strip's [`quarter_chord_sweep_cos`] from `mesh`.
    #[must_use]
    pub fn swept(self, mesh: &volar_geom::mesh::Mesh) -> Self {
        Self {
            sweep_cos: Some(mesh.strips.iter().map(quarter_chord_sweep_cos).collect()),
            ..self
        }
    }
}

/// Simple sweep theory on one lookup: the section polar asked at
/// `cl / c^2`, its cd and cm scaled by `c^2` (`c` the strip's cosine of
/// sweep); the slopes are unchanged (`d(c^2 cd(cl/c^2))/dcl = cd'`).
fn swept_lookup(
    lookup: impl Fn(f64) -> Option<SectionPolar>,
    cl: f64,
    cos: f64,
) -> Option<SectionPolar> {
    let c2 = cos * cos;
    lookup(cl / c2).map(|p| SectionPolar {
        cd: p.cd * c2,
        cm: p.cm * c2,
        ..p
    })
}

/// One solve's (or trim's) lookups through a [`PolarSetup`]: each strip's
/// lookup is shared by its moment and its drag (asked at the same cl one
/// after the other), and the last lookup of each strip's drag is recorded
/// for the clamp report.
struct SharedLookup<'s, 'p> {
    setup: &'s PolarSetup<'p>,
    reynolds: &'s [f64],
    mach: f64,
    /// Each strip's own Mach number, in place of `mach`.
    machs: Option<&'s [f64]>,
    last: std::cell::Cell<Option<(usize, u64, Option<SectionPolar>)>>,
    seen: std::cell::RefCell<Vec<Clamped>>,
}

impl<'s, 'p> SharedLookup<'s, 'p> {
    fn new(setup: &'s PolarSetup<'p>, reynolds: &'s [f64], mach: f64) -> Self {
        assert!(
            setup
                .sweep_cos
                .as_ref()
                .is_none_or(|c| c.len() == setup.weights.len()),
            "one sweep cosine per strip"
        );
        assert!(
            setup.sweep_cos.is_none() || setup.polars.sweep_cos.is_none(),
            "simple sweep theory switched on twice (the setup's and the polars')"
        );
        assert!(
            setup
                .polars
                .sweep_cos
                .as_ref()
                .is_none_or(|c| c.len() == setup.weights.len()),
            "one sweep cosine per strip"
        );
        Self {
            setup,
            reynolds,
            mach,
            machs: None,
            last: std::cell::Cell::new(None),
            seen: std::cell::RefCell::new(vec![Clamped::default(); setup.weights.len()]),
        }
    }

    fn at(&self, j: usize, cl: f64) -> Option<SectionPolar> {
        if let Some((k, bits, p)) = self.last.get()
            && k == j
            && bits == cl.to_bits()
        {
            return p;
        }
        let w = &self.setup.weights[j];
        let mach = self.machs.map_or(self.mach, |m| m[j]);
        let (p, mach) = match &self.setup.sweep_cos {
            Some(c) => {
                let at = |cl: f64| strip_lookup(self.setup.polars, w, cl, self.reynolds[j], mach);
                (swept_lookup(at, cl, c[j]), mach)
            }
            // T1455: the polars' own sweep, if any.
            None => self
                .setup
                .polars
                .lookup_strip(w, j, cl, self.reynolds[j], mach),
        };
        // T1354: Lock's wave drag on top.
        let p = match &self.setup.polars.wave_drag {
            Some(w) => p.map(|p| w.add(j, cl, mach, p)),
            None => p,
        };
        self.last.set(Some((j, cl.to_bits(), p)));
        p
    }

    fn drag(&self, j: usize, cl: f64) -> Option<(f64, f64)> {
        let p = self.at(j, cl);
        self.seen.borrow_mut()[j] = p.map_or(Clamped::default(), |p| p.clamped);
        // T2657: a strip no polar covers keeps its CDCL.
        p.map(|p| (p.cd, p.dcd_dcl))
            .or_else(|| self.setup.weights[j].cdcl_drag(cl))
    }

    fn moment(&self, j: usize, cl: f64) -> Option<(f64, f64)> {
        self.at(j, cl).map(|p| (p.cm, p.dcm_dcl))
    }

    fn clamps(self) -> StripClamps {
        clamped_strips(self.seen.into_inner())
    }
}

/// [`solve_with_span_polars`] with the strips' weights built beforehand
/// ([`PolarSetup`]), for many states of one configuration; each strip's
/// lookup is done once per solve and shared by its drag and its moment.
/// Equal to [`solve_with_span_polars`] bit for bit.
///
/// # Errors
/// As [`solve_with_span_polars`] (a [`PolarSolveError::StripCount`] also
/// when the setup's weights do not cover the mesh's strips).
pub fn solve_with_polar_setup(
    prepared: &crate::exec::Prepared,
    file: &volar_io::avl::AvlFile,
    mesh: &volar_geom::mesh::Mesh,
    point: &crate::exec::OperatingPoint,
    deldes: &[f64],
    setup: Option<&PolarSetup<'_>>,
    reynolds: &[f64],
) -> Result<crate::exec::Solution, PolarSolveError> {
    let Some(setup) = setup else {
        return prepared
            .solve(file, mesh, point, deldes)
            .map_err(PolarSolveError::Solve);
    };
    let n = mesh.strips.len();
    if reynolds.len() != n || setup.weights.len() != n {
        return Err(PolarSolveError::StripCount {
            strips: n,
            reynolds: reynolds.len(),
        });
    }
    check_sweep(
        n,
        [setup.polars.sweep_cos.as_ref(), setup.sweep_cos.as_ref()],
    )?;
    let shared = SharedLookup::new(setup, reynolds, point.mach);
    let drag = |j: usize, cl: f64| shared.drag(j, cl);
    let moment = |j: usize, cl: f64| shared.moment(j, cl);
    prepared
        .solve_with_polar_moments(file, mesh, point, deldes, &drag, &moment)
        .map_err(PolarSolveError::Solve)
}

/// [`crate::exec::exec_with_polars`] with a [`PolarSetup`] built
/// beforehand (for many trims of one configuration) and the strips'
/// Reynolds numbers: each strip's lookup is shared by its moment and drag,
/// and the strips whose lookups clamped at the trimmed state (the trim's
/// last solve) come back with the trim.
///
/// # Errors
/// As [`crate::exec::exec`].
///
/// # Panics
/// As [`crate::exec::exec_with_setup`], or if `reynolds`, the setup's
/// weights or a sweep cosine list (the polars' or the setup's, T1466) do
/// not cover the mesh's strips.
#[allow(clippy::too_many_arguments)]
pub fn trim_with_polar_setup(
    prepared: &crate::exec::Prepared,
    file: &volar_io::avl::AvlFile,
    mesh: &volar_geom::mesh::Mesh,
    icon: &[usize],
    conval: &[f64],
    start: &crate::exec::OperatingPoint,
    deldes: &[f64],
    niter: usize,
    axes: crate::exec::AxisOptions,
    opts: crate::exec::TrimOptions,
    setup: &PolarSetup<'_>,
    reynolds: &[f64],
) -> Result<(crate::exec::Trimmed, StripClamps), crate::exec::TrimError> {
    trim_inner(
        prepared, file, mesh, icon, conval, start, deldes, niter, axes, opts, setup, reynolds, None,
    )
}

/// [`trim_with_polar_setup`] with each strip's own Reynolds and Mach
/// numbers ([`StripConditions`]); with every strip at the run case's Mach
/// number it equals [`trim_with_polar_setup`] bit for bit.
///
/// # Errors
/// As [`crate::exec::exec`].
///
/// # Panics
/// As [`trim_with_polar_setup`], or if the Mach list does not cover the
/// strips.
#[allow(clippy::too_many_arguments)]
pub fn trim_with_conditions(
    prepared: &crate::exec::Prepared,
    file: &volar_io::avl::AvlFile,
    mesh: &volar_geom::mesh::Mesh,
    icon: &[usize],
    conval: &[f64],
    start: &crate::exec::OperatingPoint,
    deldes: &[f64],
    niter: usize,
    axes: crate::exec::AxisOptions,
    opts: crate::exec::TrimOptions,
    setup: &PolarSetup<'_>,
    conditions: &StripConditions,
) -> Result<(crate::exec::Trimmed, StripClamps), crate::exec::TrimError> {
    assert_eq!(
        conditions.mach.len(),
        mesh.strips.len(),
        "one Mach number per strip"
    );
    trim_inner(
        prepared,
        file,
        mesh,
        icon,
        conval,
        start,
        deldes,
        niter,
        axes,
        opts,
        setup,
        &conditions.reynolds,
        Some(&conditions.mach),
    )
}

#[allow(clippy::too_many_arguments)]
fn trim_inner(
    prepared: &crate::exec::Prepared,
    file: &volar_io::avl::AvlFile,
    mesh: &volar_geom::mesh::Mesh,
    icon: &[usize],
    conval: &[f64],
    start: &crate::exec::OperatingPoint,
    deldes: &[f64],
    niter: usize,
    axes: crate::exec::AxisOptions,
    opts: crate::exec::TrimOptions,
    setup: &PolarSetup<'_>,
    reynolds: &[f64],
    machs: Option<&[f64]>,
) -> Result<(crate::exec::Trimmed, StripClamps), crate::exec::TrimError> {
    let n = mesh.strips.len();
    assert!(
        reynolds.len() == n && setup.weights.len() == n,
        "one Reynolds number and one weight per strip"
    );
    // T1466: as the solves refuse it (`PolarSolveError::SweepCount`).
    if let Err(e) = check_sweep(
        n,
        [setup.polars.sweep_cos.as_ref(), setup.sweep_cos.as_ref()],
    ) {
        panic!("{e}");
    }
    let mut shared = SharedLookup::new(setup, reynolds, start.mach);
    shared.machs = machs;
    let drag = |j: usize, cl: f64| shared.drag(j, cl);
    let moment = |j: usize, cl: f64| shared.moment(j, cl);
    let trimmed = crate::exec::exec_with_polars(
        prepared, file, mesh, icon, conval, start, deldes, niter, axes, opts, &drag, &moment,
    )?;
    Ok((trimmed, shared.clamps()))
}

/// Why [`solve_case_with_polars`] gave no solution.
#[derive(Debug, Clone, PartialEq)]
pub enum CasePolarSolveError {
    /// The side file could not be read.
    Polars(CasePolarsError),
    /// The run case's point could not be set directly (no such case, or
    /// it needs trim).
    Direct(crate::exec::DirectError),
    /// The case has polars but no run file to give the speed and density.
    NoRunFile,
    /// The run case's density is not an ISA one.
    Density(DensityOutsideIsa),
    /// The solve.
    Solve(PolarSolveError),
    /// The trim ([`trim_case_with_polars`]).
    Trim(crate::exec::TrimError),
    /// A mass-file unit VOLAR cannot turn into SI.
    Units(UnknownUnit),
}

impl std::fmt::Display for CasePolarSolveError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Polars(e) => write!(f, "{e}"),
            Self::Direct(e) => write!(f, "{e}"),
            Self::NoRunFile => write!(
                f,
                "section polars need the run case's velocity and density: the case has no run file"
            ),
            Self::Density(e) => write!(f, "{e}"),
            Self::Solve(e) => write!(f, "{e}"),
            Self::Trim(e) => write!(f, "{e}"),
            Self::Units(e) => write!(f, "{e}"),
        }
    }
}

impl std::error::Error for CasePolarSolveError {}

/// A run case solved with the case's section polars (VOLAR's own,
/// improvement plan P5-P7): the side file from [`case_polars`], the
/// strips' Reynolds numbers from run case `irun`'s velocity and density
/// (with the geometry, turned into SI with the mass file's units,
/// [`strip_conditions_in_units`]; SI without a mass file), the run case's
/// point as
/// [`crate::exec::operating_point`] sets it, and [`solve_with_span_polars`].
/// A case without a side file is [`crate::exec::Prepared::solve`] of that
/// point, bit for bit. Only run cases whose variables are set directly can
/// be solved here (trim with polars is a later task).
///
/// # Errors
/// [`CasePolarSolveError`].
pub fn solve_case_with_polars(
    prepared: &crate::exec::Prepared,
    case: &volar_io::case::Case,
    mesh: &volar_geom::mesh::Mesh,
    irun: usize,
    axes: crate::exec::AxisOptions,
    deldes: &[f64],
) -> Result<crate::exec::Solution, CasePolarSolveError> {
    let polars = case_polars(case).map_err(CasePolarSolveError::Polars)?;
    let point =
        crate::exec::operating_point(&case.run, &case.avl.header, mesh.n_controls, irun, axes)
            .map_err(CasePolarSolveError::Direct)?;
    let Some(polars) = polars else {
        return prepared
            .solve(&case.avl, mesh, &point, deldes)
            .map_err(|e| CasePolarSolveError::Solve(PolarSolveError::Solve(e)));
    };
    if case_polars_swept(case).map_err(CasePolarSolveError::Polars)? {
        let session =
            PolarSession::for_case(case, mesh, irun)?.ok_or(CasePolarSolveError::NoRunFile)?;
        return session
            .solve(prepared, &case.avl, mesh, &point, deldes)
            .map_err(CasePolarSolveError::Solve);
    }
    let volar_io::case::RunFile::Read { tables, .. } = &case.run else {
        return Err(CasePolarSolveError::NoRunFile);
    };
    let reynolds = case_conditions(case, mesh, &tables.parval[irun])?.reynolds;
    solve_with_span_polars(
        prepared,
        &case.avl,
        mesh,
        &point,
        deldes,
        Some(&polars),
        &reynolds,
    )
    .map_err(CasePolarSolveError::Solve)
}

/// A run case trimmed with the case's section polars (VOLAR's own,
/// improvement plan P5-P7): [`case_polars`], the strips' Reynolds numbers
/// from run case `irun` (as [`solve_case_with_polars`]), its constraints
/// ([`crate::exec::case_constraints`]) and [`crate::exec::exec_with_polars`]
/// from a fresh start (every variable zero, as an AVL session starts),
/// `niter` Newton iterations at most. A case without a side file trims as
/// [`crate::exec::exec_with_options`], bit for bit. `prepared` must be
/// built at the run case's Mach number and reference point.
///
/// # Errors
/// [`CasePolarSolveError`].
///
/// # Panics
/// If `prepared` serves another Mach number or reference point.
#[allow(clippy::too_many_arguments)]
pub fn trim_case_with_polars(
    prepared: &crate::exec::Prepared,
    case: &volar_io::case::Case,
    mesh: &volar_geom::mesh::Mesh,
    irun: usize,
    axes: crate::exec::AxisOptions,
    opts: crate::exec::TrimOptions,
    deldes: &[f64],
    niter: usize,
) -> Result<crate::exec::Trimmed, CasePolarSolveError> {
    trim_case_with_polars_clamps(prepared, case, mesh, irun, axes, opts, deldes, niter)
        .map(|(t, _)| t)
}

/// [`trim_case_with_polars`] that also reports which strips' lookups
/// clamped at the trimmed state (the solve the trim returns), as
/// [`solve_with_span_polars_clamps`] reports them for a solve. The trim
/// is [`trim_case_with_polars`]' bit for bit; without a side file the
/// list is empty.
///
/// # Errors
/// [`CasePolarSolveError`].
///
/// # Panics
/// As [`trim_case_with_polars`].
#[allow(clippy::too_many_arguments)]
pub fn trim_case_with_polars_clamps(
    prepared: &crate::exec::Prepared,
    case: &volar_io::case::Case,
    mesh: &volar_geom::mesh::Mesh,
    irun: usize,
    axes: crate::exec::AxisOptions,
    opts: crate::exec::TrimOptions,
    deldes: &[f64],
    niter: usize,
) -> Result<(crate::exec::Trimmed, StripClamps), CasePolarSolveError> {
    let polars = case_polars(case).map_err(CasePolarSolveError::Polars)?;
    let run = crate::exec::case_constraints(&case.run, &case.avl.header, mesh.n_controls, irun)
        .map_err(CasePolarSolveError::Direct)?;
    let start = crate::exec::OperatingPoint {
        alpha: 0.0,
        beta: 0.0,
        wrot: volar_geom::Vec3::ZERO,
        delcon: vec![0.0; mesh.n_controls],
        mach: run.mach,
        xyz_ref: run.xyz_ref,
        cdref: run.cdref,
    };
    let (icon, conval) = (&run.icon, &run.conval);
    let Some(polars) = polars else {
        return crate::exec::exec_with_options(
            prepared, &case.avl, mesh, icon, conval, &start, deldes, niter, axes, opts,
        )
        .map(|t| (t, Vec::new()))
        .map_err(CasePolarSolveError::Trim);
    };
    if case_polars_swept(case).map_err(CasePolarSolveError::Polars)? {
        let session =
            PolarSession::for_case(case, mesh, irun)?.ok_or(CasePolarSolveError::NoRunFile)?;
        return session
            .trim(
                prepared, &case.avl, mesh, icon, conval, &start, deldes, niter, axes, opts,
            )
            .map_err(CasePolarSolveError::Trim);
    }
    let volar_io::case::RunFile::Read { tables, .. } = &case.run else {
        return Err(CasePolarSolveError::NoRunFile);
    };
    let reynolds = case_conditions(case, mesh, &tables.parval[irun])?.reynolds;
    let setup = PolarSetup::new(&polars, &case.avl)
        .map_err(|e| CasePolarSolveError::Solve(PolarSolveError::Spacing(e)))?;
    trim_with_polar_setup(
        prepared, &case.avl, mesh, icon, conval, &start, deldes, niter, axes, opts, &setup,
        &reynolds,
    )
    .map_err(CasePolarSolveError::Trim)
}

fn clamped_strips(seen: Vec<Clamped>) -> StripClamps {
    seen.into_iter()
        .enumerate()
        .filter(|(_, c)| c.any())
        .collect()
}

/// The strips whose polar lookups clamped in a solve, with what clamped:
/// `(strip, Clamped)` in strip order, only strips where
/// [`Clamped::any`] holds.
pub type StripClamps = Vec<(usize, Clamped)>;

/// [`solve_with_span_polars`] that also reports which strips' lookups
/// went past a table's edge (cl, Reynolds or Mach number), at the cl each
/// strip had in the solve, so a caller can warn. The solution equals
/// [`solve_with_span_polars`]' bit for bit. Without polars the list is
/// empty.
///
/// # Errors
/// As [`solve_with_span_polars`].
pub fn solve_with_span_polars_clamps(
    prepared: &crate::exec::Prepared,
    file: &volar_io::avl::AvlFile,
    mesh: &volar_geom::mesh::Mesh,
    point: &crate::exec::OperatingPoint,
    deldes: &[f64],
    polars: Option<&SpanPolars>,
    reynolds: &[f64],
) -> Result<(crate::exec::Solution, StripClamps), PolarSolveError> {
    let Some(polars) = polars else {
        let s = solve_with_span_polars(prepared, file, mesh, point, deldes, None, reynolds)?;
        return Ok((s, Vec::new()));
    };
    if reynolds.len() != mesh.strips.len() {
        return Err(PolarSolveError::StripCount {
            strips: mesh.strips.len(),
            reynolds: reynolds.len(),
        });
    }
    check_sweep(mesh.strips.len(), [polars.sweep_cos.as_ref(), None])?;
    let setup = PolarSetup::new(polars, file).map_err(PolarSolveError::Spacing)?;
    let shared = SharedLookup::new(&setup, reynolds, point.mach);
    let drag = |j: usize, cl: f64| shared.drag(j, cl);
    let moment = |j: usize, cl: f64| shared.moment(j, cl);
    let solution = prepared
        .solve_with_polar_moments(file, mesh, point, deldes, &drag, &moment)
        .map_err(PolarSolveError::Solve)?;
    Ok((solution, shared.clamps()))
}

/// Lock's wave drag's share of CDvis at `point` (T1371): the solve's
/// viscous step again with each strip's lookup replaced by its wave drag
/// alone ([`WaveDrag::at`] at the cl the solve looks the strip up at, for
/// the strips that have a polar), so each strip's share goes through the
/// same projection onto the freestream (`CDV_LSTRP`, with the strip's
/// effective velocity) and area weighting as its profile drag. Its sum
/// over the surfaces is the CDvis (and CD) rise the wave drag causes,
/// which the law at the listed cl alone misses by up to 7e-9 relative on
/// b737. `Ok(0.0)` without polars or without wave drag.
///
/// # Errors
/// As [`solve_with_span_polars`].
pub fn wave_drag_share(
    prepared: &crate::exec::Prepared,
    file: &volar_io::avl::AvlFile,
    mesh: &volar_geom::mesh::Mesh,
    point: &crate::exec::OperatingPoint,
    deldes: &[f64],
    polars: Option<&SpanPolars>,
    reynolds: &[f64],
) -> Result<f64, PolarSolveError> {
    let Some(polars) = polars else {
        return Ok(0.0);
    };
    let Some(wave) = &polars.wave_drag else {
        return Ok(0.0);
    };
    if reynolds.len() != mesh.strips.len() {
        return Err(PolarSolveError::StripCount {
            strips: mesh.strips.len(),
            reynolds: reynolds.len(),
        });
    }
    check_sweep(mesh.strips.len(), [polars.sweep_cos.as_ref(), None])?;
    let setup = PolarSetup::new(polars, file).map_err(PolarSolveError::Spacing)?;
    let shared = SharedLookup::new(&setup, reynolds, point.mach);
    let drag = |j: usize, cl: f64| {
        let m = polars.strip_mach(j, point.mach);
        shared.at(j, cl).map(|_| wave.at(j, cl, m))
    };
    let solution = prepared
        .solve_with_polars(file, mesh, point, deldes, &drag)
        .map_err(PolarSolveError::Solve)?;
    Ok(solution.surface_cdv.iter().sum())
}

/// What a solved state's strips read from their section polars, from the
/// solution alone ([`PolarSetup::reading`], T3621).
#[derive(Debug, Clone, PartialEq)]
pub struct PolarReading {
    /// The strips past a table's edge, as [`solve_with_span_polars_clamps`]
    /// lists them.
    pub clamps: StripClamps,
    /// With a wave drag its share of CDvis, as [`wave_drag_share`] solves the
    /// state again for.
    pub wave_share: Option<f64>,
}

impl PolarSetup<'_> {
    /// What the strips of `solution` read from these polars, without another
    /// solve: each strip's lookup at the lift coefficient that the solve
    /// looked it up at ([`crate::exec::Solution::strip_clv`]). `solution` is
    /// the state's at `point` with this setup, the strips' `reynolds` (and
    /// `machs`, their Mach numbers, instead of the point's) and the force
    /// options `forces`, from a solve or a trim's last one. A solve without
    /// viscous drag reads none.
    ///
    /// # Errors
    /// As [`solve_with_polar_setup`], and [`PolarSolveError::MachCount`].
    #[allow(clippy::too_many_arguments)]
    pub fn reading(
        &self,
        forces: crate::ForceOptions,
        file: &volar_io::avl::AvlFile,
        mesh: &volar_geom::mesh::Mesh,
        point: &crate::exec::OperatingPoint,
        solution: &crate::exec::Solution,
        reynolds: &[f64],
        machs: Option<&[f64]>,
    ) -> Result<PolarReading, PolarSolveError> {
        let n = mesh.strips.len();
        if reynolds.len() != n || self.weights.len() != n {
            return Err(PolarSolveError::StripCount {
                strips: n,
                reynolds: reynolds.len(),
            });
        }
        check_sweep(n, [self.polars.sweep_cos.as_ref(), self.sweep_cos.as_ref()])?;
        if let Some(m) = machs
            && m.len() != n
        {
            return Err(PolarSolveError::MachCount {
                strips: n,
                mach: m.len(),
            });
        }
        let wave = self.polars.wave_drag.as_ref();
        if !forces.viscous {
            return Ok(PolarReading {
                clamps: Vec::new(),
                wave_share: wave.map(|_| 0.0),
            });
        }
        let mut shared = SharedLookup::new(self, reynolds, point.mach);
        shared.machs = machs;
        let mut cdv = vec![0.0; n];
        for (j, &cl) in solution.strip_clv.iter().enumerate() {
            let _ = shared.drag(j, cl);
            if let (Some(w), Some(_)) = (wave, shared.at(j, cl)) {
                let m = (self.polars).strip_mach(j, machs.map_or(point.mach, |m| m[j]));
                let (s, r) = (&mesh.strips[j], point.xyz_ref);
                let cd = w.at(j, cl, m).0;
                cdv[j] = crate::sfforc::drag_along_flight(s, &solution.flow, r, cd);
            }
        }
        let refs = crate::exec::references(&file.header);
        Ok(PolarReading {
            clamps: shared.clamps(),
            wave_share: wave.map(|_| {
                let each = crate::totals::surface_viscous_drag(mesh, &cdv, refs);
                each.iter().sum()
            }),
        })
    }
}

/// [`PolarSetup::reading`] with `polars`, their weights on `file` built here.
///
/// # Errors
/// As [`solve_with_span_polars`].
pub fn polar_reading(
    forces: crate::ForceOptions,
    file: &volar_io::avl::AvlFile,
    mesh: &volar_geom::mesh::Mesh,
    point: &crate::exec::OperatingPoint,
    solution: &crate::exec::Solution,
    polars: &SpanPolars,
    reynolds: &[f64],
) -> Result<PolarReading, PolarSolveError> {
    PolarSetup::new(polars, file)
        .map_err(PolarSolveError::Spacing)?
        .reading(forces, file, mesh, point, solution, reynolds, None)
}

/// [`solve_with_span_polars`] for many states at once, in parallel (as
/// [`crate::exec::Prepared::solve_batch`] runs them, but each state solved
/// exactly as [`solve_with_span_polars`] solves it alone, bit for bit), for
/// sweeps with section polars. The results keep the order of `points`.
#[must_use]
pub fn solve_batch_with_polars(
    prepared: &crate::exec::Prepared,
    file: &volar_io::avl::AvlFile,
    mesh: &volar_geom::mesh::Mesh,
    points: &[crate::exec::OperatingPoint],
    deldes: &[f64],
    polars: Option<&SpanPolars>,
    reynolds: &[f64],
) -> Vec<Result<crate::exec::Solution, PolarSolveError>> {
    use rayon::prelude::*;
    let setup = match polars.map(|p| PolarSetup::new(p, file)).transpose() {
        Ok(s) => s,
        Err(e) => return vec![Err(PolarSolveError::Spacing(e)); points.len()],
    };
    if polars.is_some() && reynolds.len() != mesh.strips.len() {
        let e = PolarSolveError::StripCount {
            strips: mesh.strips.len(),
            reynolds: reynolds.len(),
        };
        return vec![Err(e); points.len()];
    }
    if let Err(e) = check_sweep(
        mesh.strips.len(),
        [polars.and_then(|p| p.sweep_cos.as_ref()), None],
    ) {
        return vec![Err(e); points.len()];
    }
    points
        .par_iter()
        .map(|p| solve_with_polar_setup(prepared, file, mesh, p, deldes, setup.as_ref(), reynolds))
        .collect()
}

/// [`solve_batch_with_polars`] that also reports each state's clamped
/// strips, as [`solve_with_span_polars_clamps`] reports them for that
/// state alone.
#[must_use]
pub fn solve_batch_with_polars_clamps(
    prepared: &crate::exec::Prepared,
    file: &volar_io::avl::AvlFile,
    mesh: &volar_geom::mesh::Mesh,
    points: &[crate::exec::OperatingPoint],
    deldes: &[f64],
    polars: Option<&SpanPolars>,
    reynolds: &[f64],
) -> Vec<Result<(crate::exec::Solution, StripClamps), PolarSolveError>> {
    use rayon::prelude::*;
    points
        .par_iter()
        .map(|p| solve_with_span_polars_clamps(prepared, file, mesh, p, deldes, polars, reynolds))
        .collect()
}

/// A sweep row ([`crate::sweep::row`]) of a state solved with polars, and
/// how many of its strips' lookups clamped (`None` for a failed state).
#[must_use]
pub fn polar_row(
    point: &crate::exec::OperatingPoint,
    result: &Result<(crate::exec::Solution, StripClamps), PolarSolveError>,
) -> (crate::sweep::SweepRow, Option<usize>) {
    match result {
        Ok((solution, clamps)) => (
            crate::sweep::row(point, &Ok(solution.clone())),
            Some(clamps.len()),
        ),
        Err(e) => {
            let row = crate::sweep::SweepRow {
                alpha: point.alpha,
                beta: point.beta,
                wrot: [point.wrot.x, point.wrot.y, point.wrot.z],
                delcon: point.delcon.clone(),
                designs: Vec::new(),
                mach: None,
                result: Err(e.to_string().replace(',', ";").replace(['\n', '\r'], " ")),
                derivatives: None,
                printed_moments: None,
                past_mcr: None,
            };
            (row, None)
        }
    }
}

/// The column [`polar_table_csv`] adds before `error`: how many strips'
/// lookups clamped in the state.
pub const CLAMPED_COLUMN: &str = "clamped";

/// A sweep table with polars: [`crate::sweep::table_csv`] of the rows
/// with the [`CLAMPED_COLUMN`] before `error` (empty for a failed state).
///
/// # Errors
/// As [`crate::sweep::table_csv`].
pub fn polar_table_csv(
    rows: &[(crate::sweep::SweepRow, Option<usize>)],
) -> Result<String, crate::sweep::TableError> {
    let plain: Vec<crate::sweep::SweepRow> = rows.iter().map(|(r, _)| r.clone()).collect();
    let text = crate::sweep::table_csv(&plain)?;
    let mut out = String::with_capacity(text.len() + 8 * rows.len());
    for (k, line) in text.lines().enumerate() {
        // The error text holds no comma (table_csv writes them as
        // semicolons): the last comma starts the error field.
        let cut = line.rfind(',').unwrap_or(line.len());
        let extra = if k == 0 {
            CLAMPED_COLUMN.to_string()
        } else {
            rows[k - 1].1.map_or(String::new(), |n| n.to_string())
        };
        out.push_str(&line[..cut]);
        out.push(',');
        out.push_str(&extra);
        out.push_str(&line[cut..]);
        out.push('\n');
    }
    Ok(out)
}

/// Reads [`polar_table_csv`]'s text back.
///
/// # Errors
/// [`crate::sweep::TableError::Header`] when the header has no
/// [`CLAMPED_COLUMN`] before `error`, [`crate::sweep::TableError::Line`]
/// for a line whose count does not read (or is given for a failed state,
/// or missing for a solved one), else as [`crate::sweep::read_table_csv`].
pub fn read_polar_table_csv(
    text: &str,
) -> Result<Vec<(crate::sweep::SweepRow, Option<usize>)>, crate::sweep::TableError> {
    use crate::sweep::TableError;
    let mut plain = String::with_capacity(text.len());
    let mut counts = Vec::new();
    for (k, line) in text.lines().enumerate() {
        let cut = line.rfind(',').ok_or(if k == 0 {
            TableError::Header
        } else {
            TableError::Line { line: k + 1 }
        })?;
        let (head, error) = line.split_at(cut);
        let col = head.rfind(',').map_or(0, |c| c + 1);
        let field = &head[col..];
        if k == 0 {
            if field != CLAMPED_COLUMN {
                return Err(TableError::Header);
            }
        } else if field.is_empty() {
            counts.push(None);
        } else {
            let n = field
                .parse::<usize>()
                .map_err(|_| TableError::Line { line: k + 1 })?;
            counts.push(Some(n));
        }
        plain.push_str(&head[..col.saturating_sub(1)]);
        plain.push_str(error);
        plain.push('\n');
    }
    let rows = crate::sweep::read_table_csv(&plain)?;
    for (k, (r, n)) in rows.iter().zip(&counts).enumerate() {
        if r.result.is_ok() != n.is_some() {
            return Err(TableError::Line { line: k + 2 });
        }
    }
    Ok(rows.into_iter().zip(counts).collect())
}

/// Each strip's flow conditions for the polar lookup (VOLAR's own,
/// improvement plan P4): its Reynolds number and its Mach number, in the
/// mesh's strip order.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct StripConditions {
    /// Each strip's Reynolds number.
    pub reynolds: Vec<f64>,
    /// Each strip's Mach number.
    pub mach: Vec<f64>,
}

/// [`StripConditions`] of a run case: the Reynolds numbers of
/// [`strip_reynolds_for_case`] and, for every strip, the run case's Mach
/// number (the free-stream Mach, as AVL's `CDCL` use leaves it: no sweep
/// correction).
///
/// # Errors
/// [`DensityOutsideIsa`] when the run case's density is not an ISA one.
pub fn strip_conditions_for_case(
    mesh: &volar_geom::mesh::Mesh,
    parval: &[f64; volar_dyn::sysmat::ip::TOT],
    unitl: f64,
) -> Result<StripConditions, DensityOutsideIsa> {
    let reynolds = strip_reynolds_for_case(mesh, parval, unitl)?;
    let mach = vec![parval[volar_io::run::tables::Parameter::Mach as usize]; reynolds.len()];
    Ok(StripConditions { reynolds, mach })
}

/// [`solve_with_polar_setup`] with each strip's own Reynolds and Mach
/// numbers ([`StripConditions`]) instead of the point's Mach number for
/// every strip. With every strip at the point's Mach number it equals
/// [`solve_with_polar_setup`] bit for bit.
///
/// # Errors
/// As [`solve_with_polar_setup`], and [`PolarSolveError::MachCount`] when
/// the Mach list does not cover the strips.
pub fn solve_with_conditions(
    prepared: &crate::exec::Prepared,
    file: &volar_io::avl::AvlFile,
    mesh: &volar_geom::mesh::Mesh,
    point: &crate::exec::OperatingPoint,
    deldes: &[f64],
    setup: &PolarSetup<'_>,
    conditions: &StripConditions,
) -> Result<crate::exec::Solution, PolarSolveError> {
    let n = mesh.strips.len();
    let StripConditions { reynolds, mach } = conditions;
    if reynolds.len() != n || setup.weights.len() != n {
        return Err(PolarSolveError::StripCount {
            strips: n,
            reynolds: reynolds.len(),
        });
    }
    check_sweep(
        n,
        [setup.polars.sweep_cos.as_ref(), setup.sweep_cos.as_ref()],
    )?;
    if mach.len() != n {
        return Err(PolarSolveError::MachCount {
            strips: n,
            mach: mach.len(),
        });
    }
    let mut shared = SharedLookup::new(setup, reynolds, point.mach);
    shared.machs = Some(mach);
    let drag = |j: usize, cl: f64| shared.drag(j, cl);
    let moment = |j: usize, cl: f64| shared.moment(j, cl);
    prepared
        .solve_with_polar_moments(file, mesh, point, deldes, &drag, &moment)
        .map_err(PolarSolveError::Solve)
}

/// [`wave_drag_share`] for [`solve_with_conditions`]: the wave drag's
/// share of CDvis with `setup` (swept or not) and each strip's own
/// Reynolds and Mach number from `conditions`, through the same lookups
/// and projection as that solve, so it equals the rise of its CDvis over
/// the same solve without the wave drag (T1427). `Ok(0.0)` without a
/// wave drag.
///
/// # Errors
/// As [`solve_with_conditions`].
pub fn wave_drag_share_with_conditions(
    prepared: &crate::exec::Prepared,
    file: &volar_io::avl::AvlFile,
    mesh: &volar_geom::mesh::Mesh,
    point: &crate::exec::OperatingPoint,
    deldes: &[f64],
    setup: &PolarSetup<'_>,
    conditions: &StripConditions,
) -> Result<f64, PolarSolveError> {
    let n = mesh.strips.len();
    let StripConditions { reynolds, mach } = conditions;
    if reynolds.len() != n || setup.weights.len() != n {
        return Err(PolarSolveError::StripCount {
            strips: n,
            reynolds: reynolds.len(),
        });
    }
    check_sweep(
        n,
        [setup.polars.sweep_cos.as_ref(), setup.sweep_cos.as_ref()],
    )?;
    if mach.len() != n {
        return Err(PolarSolveError::MachCount {
            strips: n,
            mach: mach.len(),
        });
    }
    let Some(wave) = &setup.polars.wave_drag else {
        return Ok(0.0);
    };
    let mut shared = SharedLookup::new(setup, reynolds, point.mach);
    shared.machs = Some(mach);
    let drag = |j: usize, cl: f64| {
        let m = setup.polars.strip_mach(j, mach[j]);
        shared.at(j, cl).map(|_| wave.at(j, cl, m))
    };
    let solution = prepared
        .solve_with_polars(file, mesh, point, deldes, &drag)
        .map_err(PolarSolveError::Solve)?;
    Ok(solution.surface_cdv.iter().sum())
}

/// [`solve_with_conditions`] for many states at once, in parallel, each
/// as [`solve_with_conditions`] solves it alone.
#[must_use]
pub fn solve_batch_with_conditions(
    prepared: &crate::exec::Prepared,
    file: &volar_io::avl::AvlFile,
    mesh: &volar_geom::mesh::Mesh,
    points: &[crate::exec::OperatingPoint],
    deldes: &[f64],
    setup: &PolarSetup<'_>,
    conditions: &StripConditions,
) -> Vec<Result<crate::exec::Solution, PolarSolveError>> {
    use rayon::prelude::*;
    points
        .par_iter()
        .map(|p| solve_with_conditions(prepared, file, mesh, p, deldes, setup, conditions))
        .collect()
}

/// Section polars of one case and run case, ready for many solves, trims
/// and sweeps: the polars, every strip's weights and its
/// [`StripConditions`], built once ([`PolarSession::for_case`]), so the CLI
/// and OPER keep one object.
#[derive(Debug, Clone, PartialEq)]
pub struct PolarSession {
    /// The polars.
    pub polars: SpanPolars,
    /// Every strip's weights ([`strip_weights`]).
    pub weights: Vec<StripWeight>,
    /// Every strip's Reynolds and Mach numbers.
    pub conditions: StripConditions,
    /// Simple sweep theory's cosines ([`PolarSetup::sweep_cos`]), `None`
    /// unless switched on with [`PolarSession::swept`].
    pub sweep_cos: Option<Vec<f64>>,
}

impl PolarSession {
    /// The session of `case`'s side file and run case `irun`
    /// ([`case_polars`], [`strip_conditions_in_units`] with the mass
    /// file's [`unit_scales`], SI without one), [`PolarSession::swept`]
    /// when the side file holds the [`SWEPT_KEYWORD`] line; `None` when the
    /// case has no side file.
    ///
    /// # Errors
    /// [`CasePolarSolveError`]: the side file, no run file, an unknown
    /// unit, the run case
    /// (`Direct`, none such), a non-ISA density or the spacing stop.
    pub fn for_case(
        case: &volar_io::case::Case,
        mesh: &volar_geom::mesh::Mesh,
        irun: usize,
    ) -> Result<Option<Self>, CasePolarSolveError> {
        let side = volar_io::case::companion_path(&case.avl_path, "polars");
        if !side.is_file() {
            return Ok(None);
        }
        Self::for_case_with(case, mesh, irun, &side).map(Some)
    }

    /// [`Self::for_case`] with the side file at `side` in place of the one
    /// beside the model.
    ///
    /// # Errors
    /// As [`Self::for_case`], also when there is no such file.
    pub fn for_case_with(
        case: &volar_io::case::Case,
        mesh: &volar_geom::mesh::Mesh,
        irun: usize,
        side: &std::path::Path,
    ) -> Result<Self, CasePolarSolveError> {
        let polars = side_file_polars(case, side).map_err(CasePolarSolveError::Polars)?;
        let volar_io::case::RunFile::Read { tables, .. } = &case.run else {
            return Err(CasePolarSolveError::NoRunFile);
        };
        if irun >= tables.nrun {
            return Err(CasePolarSolveError::Direct(
                crate::exec::DirectError::NoSuchCase {
                    case: irun,
                    nrun: tables.nrun,
                },
            ));
        }
        let parval = &tables.parval[irun];
        let conditions = case_conditions(case, mesh, parval)?;
        let weights = strip_weights(&case.avl)
            .map_err(|e| CasePolarSolveError::Solve(PolarSolveError::Spacing(e)))?;
        let session = Self {
            polars,
            weights,
            conditions,
            sweep_cos: None,
        };
        // The file was read above.
        let swept = volar_io::text::read_polar_text(side).is_ok_and(|text| side_file_swept(&text));
        Ok(if swept { session.swept(mesh) } else { session })
    }

    /// A session from polars and strip conditions held in memory (no
    /// files), for the GUI and Python callers.
    /// Polars already swept ([`SpanPolars::swept`]) give the swept session
    /// ([`PolarSession::swept`]) with plain polars, so the sweep is never
    /// applied twice.
    ///
    /// # Errors
    /// [`PolarSolveError::Spacing`] for AVL's spacing stop;
    /// [`PolarSolveError::StripCount`] or [`PolarSolveError::MachCount`]
    /// when the conditions' Reynolds or Mach list does not hold one number
    /// per strip of `mesh`.
    /// [`PolarSolveError::SweepCount`] when `polars` were swept on a mesh
    /// of another strip count.
    pub fn new(
        polars: SpanPolars,
        file: &volar_io::avl::AvlFile,
        mesh: &volar_geom::mesh::Mesh,
        conditions: StripConditions,
    ) -> Result<Self, PolarSolveError> {
        let n = mesh.strips.len();
        if conditions.reynolds.len() != n {
            return Err(PolarSolveError::StripCount {
                strips: n,
                reynolds: conditions.reynolds.len(),
            });
        }
        if conditions.mach.len() != n {
            return Err(PolarSolveError::MachCount {
                strips: n,
                mach: conditions.mach.len(),
            });
        }
        let weights = strip_weights(file).map_err(PolarSolveError::Spacing)?;
        // T1464: polars already swept (`SpanPolars::swept`) hand their
        // sweep to the session, which then equals the plain polars' session
        // switched on with `PolarSession::swept`.
        let mut polars = polars;
        check_sweep(n, [polars.sweep_cos.as_ref(), None])?;
        let sweep_cos = polars.sweep_cos.take();
        let mut conditions = conditions;
        if let Some(cos) = &sweep_cos {
            for (m, c) in conditions.mach.iter_mut().zip(cos) {
                *m *= c;
            }
        }
        Ok(Self {
            polars,
            weights,
            conditions,
            sweep_cos,
        })
    }

    /// This session with simple sweep theory switched on: each strip's
    /// Mach number times its [`quarter_chord_sweep_cos`] (as
    /// [`strip_conditions_swept`] gives them) and the setup's lookups
    /// swept ([`PolarSetup::swept`]), together. Switching on twice
    /// changes nothing more.
    #[must_use]
    pub fn swept(mut self, mesh: &volar_geom::mesh::Mesh) -> Self {
        if self.sweep_cos.is_some() {
            return self;
        }
        let cos: Vec<f64> = mesh.strips.iter().map(quarter_chord_sweep_cos).collect();
        for (m, c) in self.conditions.mach.iter_mut().zip(&cos) {
            *m *= c;
        }
        self.sweep_cos = Some(cos);
        self
    }

    /// Each strip's polar over an alpha sweep solved through this session
    /// ([`strip_polars`]), at the session's strip conditions: strip `j`'s
    /// set carries its Reynolds number and its Mach number (swept when
    /// [`PolarSession::swept`] is on).
    ///
    /// # Errors
    /// As [`strip_polars`].
    pub fn strip_polars(
        &self,
        mesh: &volar_geom::mesh::Mesh,
        points: &[crate::exec::OperatingPoint],
        solutions: &[crate::exec::Solution],
    ) -> Result<Vec<PolarSet>, StripPolarsError> {
        let mut sets = strip_polars(mesh, points, solutions, &self.conditions.reynolds)?;
        for (set, &m) in sets.iter_mut().zip(&self.conditions.mach) {
            set.mach = m;
        }
        Ok(sets)
    }

    /// A strip's sweep polar (one of [`PolarSession::strip_polars`]'s
    /// sets) beside its section polars: per row, the cd and cm that the
    /// strip's lookup ([`strip_lookup`], at the strip's Reynolds and Mach
    /// number, swept when [`PolarSession::swept`] is on) gives at the row's
    /// cl, for the GUI to draw both on one chart; `None` for a strip
    /// whose sections have no polar.
    ///
    /// # Panics
    /// If `strip` is not one of the session's strips.
    #[must_use]
    pub fn strip_polar_with_table(&self, strip: usize, set: &PolarSet) -> Option<Vec<(f64, f64)>> {
        let w = &self.weights[strip];
        let (re, mach) = (self.conditions.reynolds[strip], self.conditions.mach[strip]);
        let at = |cl: f64| strip_lookup(&self.polars, w, cl, re, mach);
        set.cl
            .iter()
            .map(|&cl| {
                match &self.sweep_cos {
                    Some(c) => swept_lookup(at, cl, c[strip]),
                    None => at(cl),
                }
                .map(|p| (p.cd, p.cm))
            })
            .collect()
    }

    /// The strip polars CSV of an alpha sweep in one call: the states
    /// solved through the session ([`PolarSession::sweep`]), their
    /// [`PolarSession::strip_polars`] beside
    /// [`PolarSession::strip_polar_with_table`], written with
    /// [`strip_polars_csv`]. It passes no design changes, so a model with
    /// DESIGN variables needs [`PolarSession::strip_polars_csv_for_with`].
    ///
    /// # Errors
    /// [`StripPolarsForError`]: the first state that did not solve, or
    /// [`strip_polars`]'s refusal.
    pub fn strip_polars_csv_for(
        &self,
        prepared: &crate::exec::Prepared,
        file: &volar_io::avl::AvlFile,
        mesh: &volar_geom::mesh::Mesh,
        points: &[crate::exec::OperatingPoint],
    ) -> Result<String, StripPolarsForError> {
        self.strip_polars_csv_for_with(prepared, file, mesh, points, &[])
    }

    /// [`PolarSession::strip_polars_csv_for`] with the design variables'
    /// changes `deldes` (one per DESIGN name, as [`PolarSession::sweep`]
    /// takes them) applied to every state.
    ///
    /// # Errors
    /// As [`PolarSession::strip_polars_csv_for`].
    pub fn strip_polars_csv_for_with(
        &self,
        prepared: &crate::exec::Prepared,
        file: &volar_io::avl::AvlFile,
        mesh: &volar_geom::mesh::Mesh,
        points: &[crate::exec::OperatingPoint],
        deldes: &[f64],
    ) -> Result<String, StripPolarsForError> {
        let solutions = self.solutions(prepared, file, mesh, points, deldes)?;
        self.strip_polars_csv_of(mesh, points, &solutions)
    }

    /// [`PolarSession::sweep`]'s solutions, or the first state's error: what
    /// [`PolarSession::strip_polars_csv_of`] and [`PolarSession::reading`]
    /// take (T3622).
    ///
    /// # Errors
    /// [`StripPolarsForError::State`].
    pub fn solutions(
        &self,
        prepared: &crate::exec::Prepared,
        file: &volar_io::avl::AvlFile,
        mesh: &volar_geom::mesh::Mesh,
        points: &[crate::exec::OperatingPoint],
        deldes: &[f64],
    ) -> Result<Vec<crate::exec::Solution>, StripPolarsForError> {
        self.sweep(prepared, file, mesh, points, deldes)
            .into_iter()
            .enumerate()
            .map(|(index, r)| r.map_err(|error| StripPolarsForError::State { index, error }))
            .collect()
    }

    /// [`PolarSession::strip_polars_csv_for_with`]'s CSV of the states
    /// `points` that are solved already ([`PolarSession::solutions`]).
    ///
    /// # Errors
    /// [`StripPolarsForError::Polars`].
    pub fn strip_polars_csv_of(
        &self,
        mesh: &volar_geom::mesh::Mesh,
        points: &[crate::exec::OperatingPoint],
        solutions: &[crate::exec::Solution],
    ) -> Result<String, StripPolarsForError> {
        let sets = self
            .strip_polars(mesh, points, solutions)
            .map_err(StripPolarsForError::Polars)?;
        let tables: Vec<_> = sets
            .iter()
            .enumerate()
            .map(|(j, set)| self.strip_polar_with_table(j, set))
            .collect();
        Ok(strip_polars_csv(&sets, &tables).expect("one table per strip, rows of its set"))
    }

    /// The element loads at `point` with the strips' profile drag from
    /// the session's polars ([`crate::exec::Prepared::loads_with_polars`],
    /// each strip at its own Reynolds and Mach number, swept when
    /// [`PolarSession::swept`] is on).
    ///
    /// # Errors
    /// As [`crate::exec::Prepared::loads_with_polars`].
    pub fn loads(
        &self,
        prepared: &crate::exec::Prepared,
        mesh: &volar_geom::mesh::Mesh,
        point: &crate::exec::OperatingPoint,
        deldes: &[f64],
    ) -> Result<Vec<crate::loads::Load>, crate::exec::SolveError> {
        let setup = self.setup();
        let mut shared = SharedLookup::new(&setup, &self.conditions.reynolds, point.mach);
        shared.machs = Some(&self.conditions.mach);
        let drag = |j: usize, cl: f64| shared.drag(j, cl);
        prepared.loads_with_polars(mesh, point, deldes, &drag)
    }

    /// Each strip's section pitching couple at `point` (the moment
    /// [`crate::sfforc::section_moment`] adds from the session's polars),
    /// per unit dynamic pressure in geometry axes, `None` for a strip the
    /// polars do not cover: the part of the moment that
    /// [`PolarSession::loads`]' forces do not carry, so that the loads'
    /// moment plus these couples gives the solve's.
    ///
    /// # Errors
    /// As [`crate::exec::Prepared::vortex_forces`].
    pub fn section_couples(
        &self,
        prepared: &crate::exec::Prepared,
        mesh: &volar_geom::mesh::Mesh,
        point: &crate::exec::OperatingPoint,
        deldes: &[f64],
    ) -> Result<Vec<Option<volar_geom::Vec3>>, crate::exec::SolveError> {
        let forces = prepared.vortex_forces(mesh, point, deldes)?;
        let r = point.xyz_ref;
        let strips = crate::sfforc::strip_forces(mesh, &forces, r);
        let derivs = crate::sfforc::strips_derivs(mesh, &forces, r, point.alpha);
        let flow = crate::Flow {
            vinf: crate::vinfab(point.alpha, point.beta).v,
            wrot: point.wrot,
        };
        let setup = self.setup();
        let mut shared = SharedLookup::new(&setup, &self.conditions.reynolds, point.mach);
        shared.machs = Some(&self.conditions.mach);
        Ok(mesh
            .strips
            .iter()
            .enumerate()
            .map(|(j, s)| {
                let camber = crate::camber::camber_moment(mesh, j, prepared.beta);
                crate::sfforc::section_moment(s, &strips[j], &derivs[j], &flow, r, camber, |cl| {
                    shared.moment(j, cl)
                })
                .map(|(m, _)| {
                    let k = s.chord * s.width * s.chord;
                    volar_geom::Vec3::new(m.x * k, m.y * k, m.z * k)
                })
            })
            .collect())
    }

    /// [`PolarSession::loads`] followed by every strip's section couple
    /// ([`PolarSession::section_couples`]) as a [`crate::loads::Load::Couple`]
    /// at the strip's quarter-chord point, surface by surface (T1144): one
    /// list whose forces and moments add to CFTOT (less the run case's
    /// CDo) and CMTOT, as a loads CSV can hold it. Strips the polars do not
    /// cover get no couple.
    ///
    /// # Errors
    /// As [`PolarSession::loads`].
    pub fn loads_with_couples(
        &self,
        prepared: &crate::exec::Prepared,
        mesh: &volar_geom::mesh::Mesh,
        point: &crate::exec::OperatingPoint,
        deldes: &[f64],
    ) -> Result<Vec<crate::loads::Load>, crate::exec::SolveError> {
        // T1300: one loop with the CLI's (`Prepared::loads_with_polar_moments`).
        let setup = self.setup();
        let mut shared = SharedLookup::new(&setup, &self.conditions.reynolds, point.mach);
        shared.machs = Some(&self.conditions.mach);
        let drag = |j: usize, cl: f64| shared.drag(j, cl);
        let moment = |j: usize, cl: f64| shared.moment(j, cl);
        prepared.loads_with_polar_moments(mesh, point, deldes, &drag, &moment)
    }

    /// [`PolarSession::loads_with_couples`] at every state of `points` (each
    /// with the design-variable values `deldes`), in parallel over the
    /// states, as [`crate::exec::Prepared::vortex_forces_batch`] does for the
    /// vortex forces (T1579). Each state is computed on its own, so the
    /// results equal a serial loop bit for bit, in `points` order, and one
    /// state's error leaves the others.
    #[must_use]
    pub fn loads_with_couples_batch(
        &self,
        prepared: &crate::exec::Prepared,
        mesh: &volar_geom::mesh::Mesh,
        points: &[crate::exec::OperatingPoint],
        deldes: &[f64],
    ) -> Vec<Result<Vec<crate::loads::Load>, crate::exec::SolveError>> {
        use rayon::prelude::*;
        points
            .par_iter()
            .map(|p| self.loads_with_couples(prepared, mesh, p, deldes))
            .collect()
    }

    /// The session's [`PolarSetup`].
    #[must_use]
    pub fn setup(&self) -> PolarSetup<'_> {
        PolarSetup {
            polars: &self.polars,
            weights: self.weights.clone(),
            sweep_cos: self.sweep_cos.clone(),
        }
    }

    /// [`solve_with_conditions`] with the session's setup and conditions.
    ///
    /// # Errors
    /// As [`solve_with_conditions`].
    pub fn solve(
        &self,
        prepared: &crate::exec::Prepared,
        file: &volar_io::avl::AvlFile,
        mesh: &volar_geom::mesh::Mesh,
        point: &crate::exec::OperatingPoint,
        deldes: &[f64],
    ) -> Result<crate::exec::Solution, PolarSolveError> {
        solve_with_conditions(
            prepared,
            file,
            mesh,
            point,
            deldes,
            &self.setup(),
            &self.conditions,
        )
    }

    /// [`PolarSetup::reading`] with the session's setup and conditions: what
    /// the strips of `solution`, [`PolarSession::solve`]'s at `point`, read.
    ///
    /// # Errors
    /// As [`PolarSession::solve`].
    pub fn reading(
        &self,
        forces: crate::ForceOptions,
        file: &volar_io::avl::AvlFile,
        mesh: &volar_geom::mesh::Mesh,
        point: &crate::exec::OperatingPoint,
        solution: &crate::exec::Solution,
    ) -> Result<PolarReading, PolarSolveError> {
        let StripConditions { reynolds, mach } = &self.conditions;
        (self.setup()).reading(forces, file, mesh, point, solution, reynolds, Some(mach))
    }

    /// [`wave_drag_share_with_conditions`] with the session's setup and
    /// conditions (T1427): the wave drag's share of [`PolarSession::solve`]'s
    /// CDvis.
    ///
    /// # Errors
    /// As [`PolarSession::solve`].
    pub fn wave_drag_share(
        &self,
        prepared: &crate::exec::Prepared,
        file: &volar_io::avl::AvlFile,
        mesh: &volar_geom::mesh::Mesh,
        point: &crate::exec::OperatingPoint,
        deldes: &[f64],
    ) -> Result<f64, PolarSolveError> {
        wave_drag_share_with_conditions(
            prepared,
            file,
            mesh,
            point,
            deldes,
            &self.setup(),
            &self.conditions,
        )
    }

    /// [`trim_with_conditions`] with the session's setup and conditions.
    ///
    /// # Errors
    /// As [`crate::exec::exec`].
    ///
    /// # Panics
    /// As [`trim_with_conditions`].
    #[allow(clippy::too_many_arguments)]
    pub fn trim(
        &self,
        prepared: &crate::exec::Prepared,
        file: &volar_io::avl::AvlFile,
        mesh: &volar_geom::mesh::Mesh,
        icon: &[usize],
        conval: &[f64],
        start: &crate::exec::OperatingPoint,
        deldes: &[f64],
        niter: usize,
        axes: crate::exec::AxisOptions,
        opts: crate::exec::TrimOptions,
    ) -> Result<(crate::exec::Trimmed, StripClamps), crate::exec::TrimError> {
        trim_with_conditions(
            prepared,
            file,
            mesh,
            icon,
            conval,
            start,
            deldes,
            niter,
            axes,
            opts,
            &self.setup(),
            &self.conditions,
        )
    }

    /// `X` on a run case as the next step of OPER's `solver` session with the
    /// polars (T1120): [`crate::exec::Session::exec`], its strips' drag and
    /// moment as [`PolarSession::trim`] gives them.
    ///
    /// # Errors
    /// As [`crate::exec::Session::exec`].
    ///
    /// # Panics
    /// If the session was made for a mesh of another strip count.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn exec_in(
        &self,
        solver: &mut crate::exec::Session,
        file: &volar_io::avl::AvlFile,
        mesh: &volar_geom::mesh::Mesh,
        run: &crate::exec::RunConstraints,
        deldes: &[f64],
        niter: usize,
        axes: crate::exec::AxisOptions,
    ) -> Result<(crate::exec::Trimmed, StripClamps), crate::exec::TrimError> {
        let StripConditions { reynolds, mach } = &self.conditions;
        let n = mesh.strips.len();
        assert!(
            [reynolds.len(), mach.len(), self.weights.len()] == [n; 3],
            "one Reynolds number, Mach number and weight per strip"
        );
        let setup = self.setup();
        let mut shared = SharedLookup::new(&setup, reynolds, run.mach);
        shared.machs = Some(mach);
        let drag = |j: usize, cl: f64| shared.drag(j, cl);
        let moment = |j: usize, cl: f64| shared.moment(j, cl);
        let sections = Some((&drag as _, Some(&moment as _)));
        let trimmed = solver.exec_with_sections(file, mesh, run, deldes, niter, axes, sections)?;
        Ok((trimmed, shared.clamps()))
    }

    /// [`solve_batch_with_conditions`] with the session's setup and
    /// conditions.
    #[must_use]
    pub fn sweep(
        &self,
        prepared: &crate::exec::Prepared,
        file: &volar_io::avl::AvlFile,
        mesh: &volar_geom::mesh::Mesh,
        points: &[crate::exec::OperatingPoint],
        deldes: &[f64],
    ) -> Vec<Result<crate::exec::Solution, PolarSolveError>> {
        solve_batch_with_conditions(
            prepared,
            file,
            mesh,
            points,
            deldes,
            &self.setup(),
            &self.conditions,
        )
    }
}

/// The cosine of a strip's quarter-chord sweep: the line from its left
/// edge's quarter-chord point to its right edge's, against the y-z plane.
#[must_use]
pub fn quarter_chord_sweep_cos(strip: &volar_geom::mesh::Strip) -> f64 {
    let (l, r) = (strip.le_left, strip.le_right);
    let dx = (r.x + 0.25 * strip.chord_right) - (l.x + 0.25 * strip.chord_left);
    let dyz = (r.y - l.y).phypot(r.z - l.z);
    let tan = dx / dyz;
    1.0 / tan.mul_add(tan, 1.0).sqrt()
}

/// [`strip_conditions_for_case`] with simple sweep theory (VOLAR's option,
/// off unless called): each strip's Mach number is the run case's times
/// its [`quarter_chord_sweep_cos`], the Mach number of the flow normal to
/// its quarter-chord line.
///
/// # Errors
/// [`DensityOutsideIsa`] when the run case's density is not an ISA one.
pub fn strip_conditions_swept(
    mesh: &volar_geom::mesh::Mesh,
    parval: &[f64; volar_dyn::sysmat::ip::TOT],
    unitl: f64,
) -> Result<StripConditions, DensityOutsideIsa> {
    let mut c = strip_conditions_for_case(mesh, parval, unitl)?;
    for (m, s) in c.mach.iter_mut().zip(&mesh.strips) {
        *m *= quarter_chord_sweep_cos(s);
    }
    Ok(c)
}

/// SI size of a case's units (VOLAR's own): metres per `Lunit`, kilograms
/// per `Munit` and seconds per `Tunit`, from the mass file's unit lines
/// (`Lunit = 1.0 ft` is 0.3048 m).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct UnitScales {
    /// Metres per `Lunit`, the `.avl` file's length unit (the mass
    /// file's `Lunit` number times its unit name's size): for the
    /// geometry.
    pub length: f64,
    /// Metres per second per velocity unit of the run case: AVL keeps the
    /// velocity in the named units (`UNCHV`, the `Lunit` and `Tunit`
    /// names, `m/s` for `Lunit = 0.3048 m`), not in `Lunit/Tunit`.
    pub velocity: f64,
    /// Kilograms per cubic metre per density unit of the run case (the
    /// `Munit` name over the `Lunit` name cubed, `UNCHD`).
    pub density: f64,
}

impl UnitScales {
    /// SI units throughout.
    pub const SI: Self = Self {
        length: 1.0,
        velocity: 1.0,
        density: 1.0,
    };
}

/// A mass-file unit name VOLAR does not know the SI size of.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnknownUnit {
    /// `"Lunit"`, `"Munit"` or `"Tunit"`.
    pub which: &'static str,
    /// The unit name as written.
    pub unit: String,
}

impl std::fmt::Display for UnknownUnit {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "{} unit \"{}\" is not one VOLAR knows (use m, cm, mm, km, ft, in for lengths, \
             kg, g, slug, lbm for masses, s, ms, min for times)",
            self.which, self.unit
        )
    }
}

impl std::error::Error for UnknownUnit {}

/// The SI size of one unit name (any case); AVL's placeholder names
/// `Lunit`, `Munit` and `Tunit` count as SI.
fn unit_size(which: &'static str, unit: &str) -> Result<f64, UnknownUnit> {
    let u = unit.trim().to_ascii_lowercase();
    let size = match (which, u.as_str()) {
        ("Lunit", "lunit" | "m" | "meter" | "meters" | "metre" | "metres") => 1.0,
        ("Lunit", "cm") => 0.01,
        ("Lunit", "mm") => 0.001,
        ("Lunit", "km") => 1000.0,
        ("Lunit", "ft" | "foot" | "feet") => 0.3048,
        ("Lunit", "in" | "inch" | "inches") => 0.0254,
        ("Munit", "munit" | "kg") => 1.0,
        ("Munit", "g") => 0.001,
        ("Munit", "slug" | "slugs") => 14.593_902_937_206_364,
        ("Munit", "lbm" | "lb" | "lbs") => 0.453_592_37,
        ("Tunit", "tunit" | "s" | "sec" | "second" | "seconds") => 1.0,
        ("Tunit", "ms") => 0.001,
        ("Tunit", "min") => 60.0,
        _ => {
            return Err(UnknownUnit {
                which,
                unit: unit.to_string(),
            });
        }
    };
    Ok(size)
}

/// The [`UnitScales`] of a mass file; SI without one. As in AVL
/// (`UNITSET`, `atrim.f`'s `SREFD = SREF*UNITL**2`), the geometry is in
/// `Lunit` (the unit line's number times its name's size), while the run
/// case's velocity and density are in the named units (`b737.mass`'s
/// `Lunit = 0.3048 m` makes them m/s and kg/m^3).
///
/// # Errors
/// [`UnknownUnit`] for a unit name VOLAR does not know.
pub fn unit_scales(mass: Option<&volar_io::mass::MassFile>) -> Result<UnitScales, UnknownUnit> {
    let Some(m) = mass else {
        return Ok(UnitScales::SI);
    };
    let l = unit_size("Lunit", &m.length_unit.unit)?;
    let mm = unit_size("Munit", &m.mass_unit.unit)?;
    let t = unit_size("Tunit", &m.time_unit.unit)?;
    Ok(UnitScales {
        length: m.length_unit.value * l,
        velocity: l / t,
        density: mm / (l * l * l),
    })
}

/// [`strip_conditions_for_case`] for a run case in the case's own units:
/// its velocity and density (in the mass file's named units) and the
/// geometry (`Lunit`) turned into SI with `scales` before the ISA
/// altitude and the Reynolds numbers are found.
///
/// # Errors
/// [`DensityOutsideIsa`] (with the density in kg/m^3) when the run case's
/// density is not an ISA one.
pub fn strip_conditions_in_units(
    mesh: &volar_geom::mesh::Mesh,
    parval: &[f64; volar_dyn::sysmat::ip::TOT],
    scales: UnitScales,
) -> Result<StripConditions, DensityOutsideIsa> {
    use volar_dyn::sysmat::ip;
    let mut si = *parval;
    si[ip::VEE] = parval[ip::VEE] * scales.velocity;
    si[ip::RHO] = parval[ip::RHO] * scales.density;
    strip_conditions_for_case(mesh, &si, scales.length)
}

/// A run case's [`StripConditions`] in the case's own units
/// ([`unit_scales`] of its mass file, [`strip_conditions_in_units`]).
fn case_conditions(
    case: &volar_io::case::Case,
    mesh: &volar_geom::mesh::Mesh,
    parval: &[f64; volar_dyn::sysmat::ip::TOT],
) -> Result<StripConditions, CasePolarSolveError> {
    let scales = unit_scales(case.mass.as_ref()).map_err(CasePolarSolveError::Units)?;
    strip_conditions_in_units(mesh, parval, scales).map_err(CasePolarSolveError::Density)
}
