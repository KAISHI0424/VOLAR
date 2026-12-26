//! Total mass, CG and inertia of a mass file, and AVL's unit bookkeeping.

use super::{MassFile, Quantity};
use crate::fortran_fmt::fortran_g;

/// Total mass, CG and inertia about the CG, in the file's named units (`kg`, `m`,
/// `kg-m^2`, ...): AVL's `RMASS0`, `XYZMASS0` and `RINER0`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MassProperties {
    /// Total mass, in mass units (`Munit` value times the table's masses).
    pub mass: f64,
    /// CG location, in length units, in the `.avl` file's axes.
    pub cg: [f64; 3],
    /// Ixx, Iyy, Izz, Ixy, Ixz, Iyz about the CG, in mass times length squared.
    /// The products are sums of `m x y` (and so on), as in the file.
    pub inertia: [f64; 6],
}

impl MassProperties {
    /// The inertia tensor as AVL stores it (`RINER0`): the moments on the diagonal
    /// and the negated products off it.
    pub fn tensor(&self) -> [[f64; 3]; 3] {
        let [ixx, iyy, izz, ixy, ixz, iyz] = self.inertia;
        [[ixx, -ixy, -ixz], [-ixy, iyy, -iyz], [-ixz, -iyz, izz]]
    }
}

/// Units derived from `Lunit`, `Munit` and `Tunit`: each is a scale factor and a
/// name, as AVL's `UNITSET` sets them.
#[derive(Debug, Clone, PartialEq)]
pub struct DerivedUnits {
    /// Force, `Munit Lunit / Tunit^2`; `slug-ft/s^2` is called `lb`, `kg-m/s^2` `N`
    /// and `g-cm/s^2` `dyn`.
    pub force: Quantity,
    /// Area, `Lunit^2`.
    pub area: Quantity,
    /// Velocity, `Lunit / Tunit`.
    pub velocity: Quantity,
    /// Acceleration, `Lunit / Tunit^2`.
    pub acceleration: Quantity,
    /// Moment of inertia, `Munit Lunit^2`.
    pub inertia: Quantity,
    /// Density, `Munit / Lunit^3`.
    pub density: Quantity,
}

impl MassFile {
    /// Total mass, CG and inertia about the CG, scaled to the named units, as AVL's
    /// `MASGET` computes them. `None` when the total mass is zero (AVL would get a
    /// CG of 0/0).
    pub fn properties(&self) -> Option<MassProperties> {
        let p = self.totals();
        (p.mass != 0.0).then_some(p)
    }

    /// [`MassFile::properties`] without the zero-mass check, exactly as AVL does it.
    // Ported from AVL 3.52 amass.f: MASGET (sums, CG, inertia about the CG, scaling)
    fn totals(&self) -> MassProperties {
        let mut sum_m = 0.0;
        let mut sum_mx = 0.0;
        let mut sum_my = 0.0;
        let mut sum_mz = 0.0;
        let mut sum_mxx = 0.0;
        let mut sum_myy = 0.0;
        let mut sum_mzz = 0.0;
        let mut sum_mxy = 0.0;
        let mut sum_mxz = 0.0;
        let mut sum_myz = 0.0;
        let mut sum_i = [0.0; 6];
        for item in &self.items {
            let mi = item.mass;
            let [xi, yi, zi] = item.xyz;
            sum_m += mi;
            sum_mx += mi * xi;
            sum_my += mi * yi;
            sum_mz += mi * zi;
            sum_mxx += mi * xi * xi;
            sum_myy += mi * yi * yi;
            sum_mzz += mi * zi * zi;
            sum_mxy += mi * xi * yi;
            sum_mxz += mi * xi * zi;
            sum_myz += mi * yi * zi;
            for (s, i) in sum_i.iter_mut().zip(item.inertia) {
                *s += i;
            }
        }
        let [sum_ixx, sum_iyy, sum_izz, sum_ixy, sum_ixz, sum_iyz] = sum_i;

        let xcg = sum_mx / sum_m;
        let ycg = sum_my / sum_m;
        let zcg = sum_mz / sum_m;

        let ixx = sum_ixx + (sum_myy + sum_mzz) - sum_m * (ycg.powi(2) + zcg.powi(2));
        let iyy = sum_iyy + (sum_mzz + sum_mxx) - sum_m * (zcg.powi(2) + xcg.powi(2));
        let izz = sum_izz + (sum_mxx + sum_myy) - sum_m * (xcg.powi(2) + ycg.powi(2));
        let ixy = sum_ixy + sum_mxy - sum_m * xcg * ycg;
        let ixz = sum_ixz + sum_mxz - sum_m * xcg * zcg;
        let iyz = sum_iyz + sum_myz - sum_m * ycg * zcg;

        let unitl = self.length_unit.value;
        let unitm = self.mass_unit.value;
        let scale_i = |i: f64| i * unitm * unitl.powi(2);
        MassProperties {
            mass: sum_m * unitm,
            cg: [xcg * unitl, ycg * unitl, zcg * unitl],
            inertia: [ixx, iyy, izz, ixy, ixz, iyz].map(scale_i),
        }
    }

    /// The derived units (force, area, velocity, acceleration, inertia, density).
    ///
    /// If a unit name is blank, the names that use it keep AVL's defaults (such as
    /// `Munit-Lunit^2`), as in a fresh AVL session. AVL also cuts names to 32
    /// bytes; VOLAR keeps them whole here, and [`MassFile::report`] prints
    /// them cut, as AVL does.
    // Ported from AVL 3.52 amass.f: UNITSET
    pub fn derived_units(&self) -> DerivedUnits {
        let (l, m, t) = (&self.length_unit, &self.mass_unit, &self.time_unit);
        let (ln, mn, tn) = (l.unit.as_str(), m.unit.as_str(), t.unit.as_str());
        let named = |names: &[&str], composed: String, default: &str| {
            if names.iter().all(|n| !n.is_empty()) {
                composed
            } else {
                default.to_string()
            }
        };
        let force = match named(
            &[mn, ln, tn],
            format!("{mn}-{ln}/{tn}^2"),
            "Munit-Lunit/Tunit^2",
        ) {
            n if n == "slug-ft/s^2" => "lb".to_string(),
            n if n == "kg-m/s^2" => "N".to_string(),
            n if n == "g-cm/s^2" => "dyn".to_string(),
            n => n,
        };
        DerivedUnits {
            force: Quantity {
                value: m.value * l.value / t.value.powi(2),
                unit: force,
            },
            area: Quantity {
                value: l.value.powi(2),
                unit: named(&[ln], format!("{ln}^2"), "Lunit^2"),
            },
            velocity: Quantity {
                value: l.value / t.value,
                unit: named(&[ln, tn], format!("{ln}/{tn}"), "Lunit/Tunit"),
            },
            acceleration: Quantity {
                value: l.value / t.value.powi(2),
                unit: named(&[ln, tn], format!("{ln}/{tn}^2"), "Lunit/Tunit^2"),
            },
            inertia: Quantity {
                value: m.value * l.value.powi(2),
                unit: named(&[mn, ln], format!("{mn}-{ln}^2"), "Munit-Lunit^2"),
            },
            density: Quantity {
                value: m.value / l.value.powi(3),
                unit: named(&[mn, ln], format!("{mn}/{ln}^3"), "Munit/Lunit^3"),
            },
        }
    }

    /// The mass summary AVL prints after reading a mass file (`MSHO` in the `OPER`
    /// menu), character for character. `xyz_ref` is the `.avl` file's reference
    /// point (`Xref Yref Zref`), in `Lunit`.
    // Ported from AVL 3.52 amass.f: MASSHO
    pub fn report(&self, xyz_ref: [f64; 3]) -> String {
        let p = self.totals();
        let r = p.tensor();
        let unitl = self.length_unit.value;
        let unitm = self.mass_unit.value;
        let g = |v: f64| fortran_g(v, 12, 4);
        let g3 = |v: [f64; 3]| v.map(g).concat();
        // AVL prints UNCHL(1:NUL) with NUL = MAX(NUL,1): an empty name
        // (a `Lunit = 1.0` line with no unit) prints as one blank.
        let printed = |u: &str| {
            if u.is_empty() {
                " ".to_string()
            } else {
                u.to_string()
            }
        };
        let lname = printed(&self.length_unit.unit);
        let mname = printed(&self.mass_unit.unit);
        let iname = self.avl_inertia_unit();

        let mut out = vec![String::new()];
        if mname != "Munit" {
            out.push(format!(" Mass        = {}  Munit", g(p.mass / unitm)));
        }
        out.push(format!(" Mass        = {}  {mname}", g(p.mass)));
        out.push(String::new());
        out.push(format!(" Ref. x,y,z  = {}  Lunit", g3(xyz_ref)));
        if lname != "Lunit" {
            out.push(format!(
                " C.G. x,y,z  = {}  Lunit",
                g3(p.cg.map(|c| c / unitl))
            ));
        }
        out.push(format!(" C.G. x,y,z  = {}  {lname}", g3(p.cg)));
        out.push(String::new());
        out.push(format!(
            " Ixx -Ixy -Ixz   | {}{}{}  |",
            g(r[0][0]),
            g(r[0][1]),
            g(r[0][2])
        ));
        out.push(format!(
            "      Iyy -Iyz = | {:12}{}{}  |  {iname}",
            "",
            g(r[1][1]),
            g(r[1][2])
        ));
        out.push(format!("           Izz   | {:24}{}  |", "", g(r[2][2])));
        let mut text = out.join("\n");
        text.push('\n');
        text
    }
}

impl MassFile {
    /// The "Apparent mass, inertia" block AVL prints after the mass summary
    /// (`APPSHO`), character for character, from the apparent mass and
    /// inertia for unit air density (`AMASS`, `AINER`: `volar_geom`'s
    /// `apparent_mass` with this file's `Lunit` value), times the file's
    /// air density (`rho`). The mass unit is printed as the summary prints
    /// it, and the inertia unit is AVL's `UNCHI` (cut at 32 bytes).
    // Ported from AVL 3.52 amass.f: APPSHO
    pub fn apparent_report(&self, mass: &[[f64; 3]; 3], inertia: &[[f64; 3]; 3]) -> String {
        let rho = self.density.value;
        let g = |v: f64| fortran_g(v * rho, 12, 4);
        let mname = if self.mass_unit.unit.is_empty() {
            " ".to_string()
        } else {
            self.mass_unit.unit.clone()
        };
        let iname = self.avl_inertia_unit();
        let (m, i) = (mass, inertia);
        let out = [
            " Apparent mass, inertia".to_string(),
            String::new(),
            format!(
                " mxx  mxy  mxz   | {}{}{}  |",
                g(m[0][0]),
                g(m[0][1]),
                g(m[0][2])
            ),
            format!(
                "      myy  myz = | {:12}{}{}  |  {mname}",
                "",
                g(m[1][1]),
                g(m[1][2])
            ),
            format!("           mzz   | {:24}{}  |", "", g(m[2][2])),
            String::new(),
            format!(
                " Ixx -Ixy -Ixz   | {}{}{}  |",
                g(i[0][0]),
                g(i[0][1]),
                g(i[0][2])
            ),
            format!(
                "      Iyy -Iyz = | {:12}{}{}  |  {iname}",
                "",
                g(i[1][1]),
                g(i[1][2])
            ),
            format!("           Izz   | {:24}{}  |", "", g(i[2][2])),
        ];
        let mut text = out.join("\n");
        text.push('\n');
        text
    }
}

impl MassFile {
    /// The inertia unit name as AVL's `UNITSET` stores it (`UNCHI`, which
    /// `MASSHO` prints), without the partial bytes of a character a cut
    /// fell inside: `UNCHM//'-'//UNCHL//'^2'`, where AVL's mass and length
    /// names still hold the partial bytes of a character their own cut fell
    /// inside ([`MassFile::unit_partial_bytes`]), cut at 32 bytes.
    /// Without both names, AVL's default `Munit-Lunit^2`.
    // Ported from AVL 3.52 amass.f: UNITSET (UNCHI)
    pub(crate) fn avl_inertia_unit(&self) -> String {
        let (m, l) = (self.mass_name(), self.length_name());
        self.avl_unit([m, l], ["-", "^2"], "Munit-Lunit^2")
    }

    /// The density unit name as [`MassFile::avl_inertia_unit`] gives the
    /// inertia's (`UNCHD`, which OPER's `M` menu and the run case files show).
    // Ported from AVL 3.52 amass.f: UNITSET (UNCHD)
    pub(crate) fn avl_density_unit(&self) -> String {
        let (m, l) = (self.mass_name(), self.length_name());
        self.avl_unit([m, l], ["/", "^3"], "Munit/Lunit^3")
    }

    /// The velocity unit name (`UNCHV`), as [`MassFile::avl_density_unit`].
    // Ported from AVL 3.52 amass.f: UNITSET (UNCHV)
    pub(crate) fn avl_velocity_unit(&self) -> String {
        let (l, t) = (self.length_name(), self.time_name());
        self.avl_unit([l, t], ["/", ""], "Lunit/Tunit")
    }

    /// The acceleration unit name (`UNCHA`), as
    /// [`MassFile::avl_density_unit`].
    // Ported from AVL 3.52 amass.f: UNITSET (UNCHA)
    pub(crate) fn avl_acceleration_unit(&self) -> String {
        let (l, t) = (self.length_name(), self.time_name());
        self.avl_unit([l, t], ["/", "^2"], "Lunit/Tunit^2")
    }

    fn length_name(&self) -> (&str, usize) {
        (&self.length_unit.unit, self.unit_partial_bytes[0])
    }

    fn mass_name(&self) -> (&str, usize) {
        (&self.mass_unit.unit, self.unit_partial_bytes[1])
    }

    fn time_name(&self) -> (&str, usize) {
        (&self.time_unit.unit, self.unit_partial_bytes[2])
    }

    /// The names `a` and `b` (each with its partial bytes), each followed by
    /// its text of `marks`, cut as `UNITSET` cuts them; `default` when one is
    /// blank.
    fn avl_unit(
        &self,
        [a, b]: [(&str, usize); 2],
        [between, after]: [&str; 2],
        default: &str,
    ) -> String {
        // AVL tests UNCHM(1:1) and UNCHL(1:1): partial bytes are not blank.
        if [a, b].contains(&("", 0)) {
            return default.to_string();
        }
        unitset_cut(&[a, (between, 0), b, (after, 0)], self.latin1)
    }
}

/// A derived unit name as AVL's `UNITSET` stores it: in `CHARACTER*32`,
/// so cut after 32 bytes (one per character in Latin-1 text), then
/// stripped of trailing blanks. A character the cut falls inside is
/// dropped (AVL keeps its first bytes, which are not text), and the blanks
/// before it stay, as they do in AVL.
#[cfg(test)]
pub(crate) fn unitset_name(name: &str, latin1: bool) -> String {
    unitset_cut(&[(name, 0)], latin1)
}

/// [`unitset_name`] of the concatenation of `parts`, each a text followed
/// by that many partial bytes of a character (not text, not blank), as
/// AVL's names hold them after a cut fell inside a character. The partial
/// bytes count toward the 32 bytes and keep the blanks before them, and
/// are left out of the result.
// Ported from AVL 3.52 amass.f: UNITSET (UNCHI = ..., CALL STRIP(UNCHI,NUI))
pub(crate) fn unitset_cut(parts: &[(&str, usize)], latin1: bool) -> String {
    let limit = super::UNIT_LENGTH;
    // AVL's bytes: Some(c) for a character, None for a partial byte.
    let mut kept: Vec<Option<char>> = Vec::new();
    let mut used = 0;
    'parts: for &(text, partial) in parts {
        for c in text.chars() {
            let len = if latin1 { 1 } else { c.len_utf8() };
            if used + len > limit {
                // The cut falls inside c: AVL keeps its first bytes.
                kept.extend(std::iter::repeat_n(None, limit - used));
                break 'parts;
            }
            kept.push(Some(c));
            used += len;
        }
        let n = partial.min(limit - used);
        kept.extend(std::iter::repeat_n(None, n));
        used += n;
        if used == limit {
            break;
        }
    }
    // STRIP: trailing blanks go; partial bytes are not blank.
    while kept.last() == Some(&Some(' ')) {
        kept.pop();
    }
    kept.into_iter().flatten().collect()
}

#[cfg(test)]
mod tests {
    use crate::mass::parse_mass;

    #[test]
    fn unitset_names_are_cut_at_32_bytes() {
        use super::unitset_name;
        assert_eq!(unitset_name("kg-m^2", false), "kg-m^2");
        let n32 = format!("kg-{}^2", "m".repeat(27));
        assert_eq!(unitset_name(&n32, false), n32);
        let n33 = format!("kg-{}^2", "m".repeat(28));
        assert_eq!(unitset_name(&n33, false), format!("kg-{}^", "m".repeat(28)));
        // Blanks at the cut are stripped.
        let blanks = format!("kg-m{}^2", " ".repeat(30));
        assert_eq!(unitset_name(&blanks, false), "kg-m");
        // UTF-8 counts bytes; Latin-1 one byte per character.
        let e = "\u{e9}";
        let wide = format!("kg-{}^2", e.repeat(14));
        assert_eq!(unitset_name(&wide, false), format!("kg-{}^", e.repeat(14)));
        assert_eq!(unitset_name(&wide, true), wide);
        // A character the cut falls inside is dropped, blanks before it stay.
        let split = format!("kg-m{}{e}^2", " ".repeat(27));
        assert_eq!(
            unitset_name(&split, false),
            format!("kg-m{}", " ".repeat(27))
        );
    }

    /// T297: a `Munit` name cut inside a 2-, 3- or 4-byte character: AVL's
    /// `UNCHM` is the name plus the character's first bytes, 32 bytes in
    /// all, so `UNCHI` (`UNCHM//'-'//...`) is cut right after them and
    /// shows only the mass name (without them).
    #[test]
    fn inertia_unit_after_a_mass_name_cut_inside_a_character() {
        for (c, n, kept) in [
            ("\u{e9}", 31, 1),
            ("\u{20ac}", 30, 2),
            ("\u{20ac}", 31, 1),
            ("\u{1f600}", 29, 3),
        ] {
            let name = "k".repeat(n);
            let f = parse_mass(&format!("Munit = 1.0 {name}{c}\nLunit = 1.0 m\n"));
            assert_eq!(f.mass_unit.unit, name);
            assert_eq!(f.unit_partial_bytes, [0, kept, 0], "{c} {n}");
            assert_eq!(f.avl_inertia_unit(), name, "{c} {n}");
            // Without the partial bytes the cut would land later.
            let mut whole = f.clone();
            whole.unit_partial_bytes = [0; 3];
            assert_eq!(whole.avl_inertia_unit(), format!("{name}-m^2")[..32]);
            // The summary prints it.
            assert!(
                f.report([0.0; 3]).contains(&format!("|  {name}\n")),
                "{c} {n}"
            );
        }
    }

    /// T297: a `Lunit` line cut at AVL's 256 bytes inside a 2-, 3- or
    /// 4-byte character right after a short name: AVL's `UNCHL` is `m`
    /// plus the character's first `kept` bytes, and with a mass name of
    /// `29 - kept` bytes, `UNCHI` reaches 33 bytes, so AVL cuts its `2`.
    #[test]
    fn inertia_unit_after_a_length_name_cut_inside_a_character() {
        for (c, kept) in [
            ("\u{e9}", 1),
            ("\u{20ac}", 1),
            ("\u{20ac}", 2),
            ("\u{1f600}", 1),
            ("\u{1f600}", 3),
        ] {
            let blanks = " ".repeat(256 - kept - 12);
            let line = format!("Lunit ={blanks}1.0 m{c}");
            assert_eq!(line.len() - c.len() + kept, 256);
            let mass = "k".repeat(29 - kept);
            let f = parse_mass(&format!("{line}\nMunit = 1.0 {mass}\n"));
            assert_eq!(f.length_unit.unit, "m", "{c} {kept}");
            assert_eq!(f.unit_partial_bytes, [kept, 0, 0], "{c} {kept}");
            assert_eq!(f.avl_inertia_unit(), format!("{mass}-m^"), "{c} {kept}");
            let mut whole = f.clone();
            whole.unit_partial_bytes = [0; 3];
            assert_eq!(whole.avl_inertia_unit(), format!("{mass}-m^2"));
        }
    }

    /// A later line for the same unit replaces its partial bytes too, and
    /// `g`/`rho` lines never set them.
    #[test]
    fn partial_bytes_follow_the_last_unit_line() {
        let long = format!("{}\u{e9}", "k".repeat(31));
        let f = parse_mass(&format!("Munit = 1.0 {long}\nMunit = 2.0 kg\n"));
        assert_eq!(f.unit_partial_bytes, [0; 3]);
        assert_eq!(f.avl_inertia_unit(), "kg-Lunit^2");
        let f = parse_mass(&format!("g = 9.81 {long}\nrho = 1.2 {long}\n"));
        assert_eq!(f.unit_partial_bytes, [0; 3]);
        let f = parse_mass(&format!("Tunit = 1.0 {long}\n"));
        assert_eq!(f.unit_partial_bytes, [0, 0, 1]);
        // No mass name: AVL's default.
        let f = parse_mass("Munit = 1.0\n");
        assert_eq!(f.avl_inertia_unit(), "Munit-Lunit^2");
    }

    #[test]
    fn single_item_is_its_own_cg_and_inertia() {
        let f = parse_mass(" 0.1773 0.02463 0.  0.2239   1.350   0.7509  2.095\n");
        let p = f.properties().unwrap();
        assert_eq!(p.mass, 0.1773);
        // (m x) / m need not give x back exactly in floating point.
        assert!((p.cg[0] - 0.02463).abs() < 1e-15 && p.cg[1] == 0.0);
        assert!((p.cg[2] - 0.2239).abs() < 1e-15);
        let [ixx, iyy, izz, ixy, ixz, iyz] = p.inertia;
        assert!((ixx - 1.350).abs() < 1e-15 && (iyy - 0.7509).abs() < 1e-15);
        assert!((izz - 2.095).abs() < 1e-15);
        assert!(ixy.abs() < 1e-15 && ixz.abs() < 1e-15 && iyz.abs() < 1e-15);
    }

    #[test]
    fn parallel_axis_theorem() {
        // Two unit point masses at x = -1 and x = +1, z = 2: CG at (0, 0, 2).
        let f = parse_mass("1 -1 0 2\n1 1 0 2\n");
        let p = f.properties().unwrap();
        assert_eq!(p.mass, 2.0);
        assert_eq!(p.cg, [0.0, 0.0, 2.0]);
        // About the CG: Ixx = 0, Iyy = Izz = 2 (m x^2 summed), no products.
        assert_eq!(p.inertia, [0.0, 2.0, 2.0, 0.0, 0.0, 0.0]);
    }

    #[test]
    fn products_of_inertia_and_tensor_signs() {
        // Masses at (1, 1, 0) and (-1, -1, 0): Ixy = sum m x y = 2.
        let f = parse_mass("1 1 1 0\n1 -1 -1 0\n");
        let p = f.properties().unwrap();
        assert_eq!(p.inertia[3], 2.0);
        assert_eq!(p.tensor()[0][1], -2.0);
        assert_eq!(p.tensor()[1][0], -2.0);
    }

    #[test]
    fn units_scale_the_results() {
        let f = parse_mass("Lunit = 0.5 m\nMunit = 2 kg\n1 2 0 0 3 0 0\n");
        let p = f.properties().unwrap();
        assert_eq!(p.mass, 2.0);
        assert_eq!(p.cg, [1.0, 0.0, 0.0]);
        assert_eq!(p.inertia[0], 3.0 * 2.0 * 0.25);
    }

    #[test]
    fn zero_mass_has_no_properties() {
        assert!(parse_mass("").properties().is_none());
        assert!(parse_mass("0 1 2 3\n").properties().is_none());
    }

    #[test]
    fn derived_unit_names() {
        let u = parse_mass("Lunit = 1 ft\nMunit = 1 slug\nTunit = 1 s\n").derived_units();
        assert_eq!(u.force.unit, "lb");
        assert_eq!(u.inertia.unit, "slug-ft^2");
        assert_eq!(u.density.unit, "slug/ft^3");
        let u = parse_mass("Lunit = 0.0254 m\nMunit = 0.001 kg\nTunit = 1 s\n").derived_units();
        assert_eq!(u.force.unit, "N");
        assert_eq!(u.velocity.unit, "m/s");
        assert_eq!(u.acceleration.unit, "m/s^2");
        assert_eq!(u.area.unit, "m^2");
        assert!((u.force.value - 0.001 * 0.0254).abs() < 1e-18);
        assert_eq!(
            parse_mass("Lunit = 1 cm\nMunit = 1 g\nTunit = 1 s\n")
                .derived_units()
                .force
                .unit,
            "dyn"
        );
    }

    #[test]
    fn default_and_blank_unit_names() {
        let u = parse_mass("").derived_units();
        assert_eq!(u.force.unit, "Munit-Lunit/Tunit^2");
        assert_eq!(u.inertia.unit, "Munit-Lunit^2");
        // A blank mass name: names using it fall back to the defaults.
        let u = parse_mass("Munit = 2\nLunit = 1 m\n").derived_units();
        assert_eq!(u.inertia.unit, "Munit-Lunit^2");
        assert_eq!(u.area.unit, "m^2");
    }

    #[test]
    fn report_for_plane_mass() {
        let f = parse_mass(
            "Lunit = 1.0 ft\nMunit = 1.0 slug\nTunit = 1.0 s\n 0.1773 0.02463 0.  0.2239   1.350   0.7509  2.095\n",
        );
        let expected = "
 Mass        =   0.1773      Munit
 Mass        =   0.1773      slug

 Ref. x,y,z  =    0.000       0.000       0.000      Lunit
 C.G. x,y,z  =   0.2463E-01   0.000      0.2239      Lunit
 C.G. x,y,z  =   0.2463E-01   0.000      0.2239      ft

 Ixx -Ixy -Ixz   |    1.350      -0.000      -0.000      |
      Iyy -Iyz = |               0.7509      -0.000      |  slug-ft^2
           Izz   |                            2.095      |
";
        assert_eq!(f.report([0.0; 3]), expected);
    }

    #[test]
    fn report_skips_the_table_unit_lines_when_names_are_the_defaults() {
        let text = parse_mass("1 1 0 0\n").report([0.0; 3]);
        assert_eq!(text.matches("Munit").count(), 2); // the mass line and the inertia unit
        assert_eq!(text.lines().filter(|l| l.contains("C.G.")).count(), 1);
    }
}
