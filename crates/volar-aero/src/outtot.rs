//! The total-forces listing of AVL's `FT` command (`OUTTOT` in
//! aoutput.f), as the text AVL prints.

use volar_io::fortran_fmt::{fortran_f, fortran_g, fortran_i};
pub(crate) use volar_io::text::byte_field;
use volar_math::Portable;

use crate::exec::{AxisOptions, OperatingPoint, Solution};
use crate::sfforc::References;

/// `DTR` as AVL sets it (`PI/180`, `PI = 4 ATAN(1)`).
const DTR: f64 = std::f64::consts::PI / 180.0;

/// The rule above and below the listing.
const RULE: &str = " ---------------------------------------------------------------";

/// `SATYPE` from `GETSA`: the axis line of the listing (`CHARACTER*50`).
// Ported from AVL 3.52 aoutput.f: GETSA
#[must_use]
pub fn axis_type(axes: AxisOptions) -> String {
    let text = if axes.standard_axes {
        "Standard axis orientation,  X fwd, Z down"
    } else {
        "Geometric axis orientation,  X aft, Z up  "
    };
    byte_field(text, 50)
}

/// The numbers of the listing, as OUTTOT prints them: angles in degrees,
/// rates per `2V` over `Bref` or `Cref`, the forces and moments with the
/// axes' signs (`DIR`), primed values about the stability axes.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct TotalForceValues {
    /// `Alpha`, `pb/2V`, `p'b/2V`.
    pub alpha: f64,
    pub pb2v: f64,
    pub pb2v_s: f64,
    /// `Beta`, `qc/2V`.
    pub beta: f64,
    pub qc2v: f64,
    /// `Mach`, `rb/2V`, `r'b/2V`.
    pub mach: f64,
    pub rb2v: f64,
    pub rb2v_s: f64,
    /// `CXtot`, `Cltot`, `Cl'tot`.
    pub cx: f64,
    pub cl_roll: f64,
    pub cl_roll_s: f64,
    /// `CYtot`, `Cmtot`.
    pub cy: f64,
    pub cm: f64,
    /// `CZtot`, `Cntot`, `Cn'tot`.
    pub cz: f64,
    pub cn: f64,
    pub cn_s: f64,
    /// `CLtot`, `CDtot`, `CDvis`, `CDind`.
    pub cl: f64,
    pub cd: f64,
    pub cdv: f64,
    pub cdi: f64,
    /// `CLff`, `CDff`, `CYff`, `e`.
    pub clff: f64,
    pub cdff: f64,
    pub cyff: f64,
    pub e: f64,
}

/// OUTTOT's arithmetic: the listing's numbers for `solution` at `point`.
// Ported from AVL 3.52 aoutput.f: OUTTOT (the values written)
#[must_use]
pub fn total_force_values(
    point: &OperatingPoint,
    solution: &Solution,
    refs: References,
    axes: AxisOptions,
) -> TotalForceValues {
    let dir = axes.dir();
    let (ca, sa) = (point.alpha.pcos(), point.alpha.psin());
    let w = point.wrot;
    let rx_s = (w.x * ca + w.z * sa) * refs.bref / 2.0;
    let rz_s = (w.z * ca - w.x * sa) * refs.bref / 2.0;
    let loads = &solution.totals.loads;
    let (cf, cm) = (loads.cf, loads.cm);
    let ff = solution.far_field.value;
    TotalForceValues {
        alpha: point.alpha / DTR,
        pb2v: dir * (w.x * refs.bref / 2.0),
        pb2v_s: dir * rx_s,
        beta: point.beta / DTR,
        qc2v: w.y * refs.cref / 2.0,
        mach: point.mach,
        rb2v: dir * (w.z * refs.bref / 2.0),
        rb2v_s: dir * rz_s,
        cx: dir * cf.x,
        cl_roll: dir * cm.x,
        cl_roll_s: dir * (cm.x * ca + cm.z * sa),
        cy: cf.y,
        cm: cm.y,
        cz: dir * cf.z,
        cn: dir * cm.z,
        cn_s: dir * (cm.z * ca - cm.x * sa),
        cl: loads.cl,
        cd: loads.cd,
        cdv: solution.totals.cdv,
        cdi: loads.cd - solution.totals.cdv,
        clff: ff.cl,
        cdff: ff.cd,
        cyff: ff.cy,
        e: ff.spanef,
    }
}

/// What the listing says about the configuration and the run case.
#[derive(Debug, Clone, PartialEq)]
pub struct TotalForceHeader<'a> {
    /// `TITLE`: the configuration's title (the first 60 bytes print).
    pub title: &'a str,
    /// `NSURF`, `NSTRIP`, `NVOR`.
    pub n_surfaces: usize,
    pub n_strips: usize,
    pub n_vortices: usize,
    /// `SREF`, `CREF`, `BREF`.
    pub refs: References,
    /// `XYZREF`.
    pub xyz_ref: [f64; 3],
    /// The axes (`GETSA`).
    pub axes: AxisOptions,
    /// `RTITLE`: the run case's title (`CHARACTER*40`).
    pub run_title: &'a str,
}

/// OUTTOT's text: the listing AVL's `FT` command writes to a file, with
/// one line per control (`DNAME`, 16 bytes) and per design variable
/// (`GNAME`), each list after a blank line. Lines end with a line feed
/// and keep the blanks Fortran leaves (`G12.5` numbers, padded titles).
/// The symmetry-plane lines OUTTOT writes go to the terminal only, so
/// they are not part of it.
// Ported from AVL 3.52 aoutput.f: OUTTOT
#[must_use]
pub fn total_forces_text(
    head: &TotalForceHeader,
    v: &TotalForceValues,
    controls: &[(&str, f64)],
    designs: &[(&str, f64)],
) -> String {
    let f = fortran_f;
    let g = |x: f64| fortran_g(x, 12, 5);
    let mut out = String::new();
    out += RULE;
    out += "\n Vortex Lattice Output -- Total Forces\n";
    out += &format!("\n Configuration: {}\n", byte_field(head.title, 60));
    out += &format!(
        "     # Surfaces ={}\n",
        fortran_i(head.n_surfaces as i64, 4)
    );
    out += &format!("     # Strips   ={}\n", fortran_i(head.n_strips as i64, 4));
    out += &format!(
        "     # Vortices ={}\n",
        fortran_i(head.n_vortices as i64, 4)
    );
    let (r, x) = (head.refs, head.xyz_ref);
    out += &format!(
        "\n  Sref ={}   Cref ={}   Bref ={}\n",
        g(r.sref),
        g(r.cref),
        g(r.bref)
    );
    out += &format!(
        "  Xref ={}   Yref ={}   Zref ={}\n",
        g(x[0]),
        g(x[1]),
        g(x[2])
    );
    out += &format!("\n {}\n", axis_type(head.axes));
    out += &format!("\n Run case: {}\n", byte_field(head.run_title, 40));
    out += &format!(
        "\n  Alpha ={}     pb/2V ={}     p'b/2V ={}\n",
        f(v.alpha, 10, 5),
        f(v.pb2v, 10, 5),
        f(v.pb2v_s, 10, 5)
    );
    out += &format!(
        "  Beta  ={}     qc/2V ={}\n",
        f(v.beta, 10, 5),
        f(v.qc2v, 10, 5)
    );
    out += &format!(
        "  Mach  ={}     rb/2V ={}     r'b/2V ={}\n",
        f(v.mach, 10, 3),
        f(v.rb2v, 10, 5),
        f(v.rb2v_s, 10, 5)
    );
    out += &format!(
        "\n  CXtot ={}     Cltot ={}     Cl'tot ={}\n",
        f(v.cx, 10, 5),
        f(v.cl_roll, 10, 5),
        f(v.cl_roll_s, 10, 5)
    );
    out += &format!(
        "  CYtot ={}     Cmtot ={}\n",
        f(v.cy, 10, 5),
        f(v.cm, 10, 5)
    );
    out += &format!(
        "  CZtot ={}     Cntot ={}     Cn'tot ={}\n",
        f(v.cz, 10, 5),
        f(v.cn, 10, 5),
        f(v.cn_s, 10, 5)
    );
    out += &format!("\n  CLtot ={}\n", f(v.cl, 10, 5));
    out += &format!("  CDtot ={}\n", f(v.cd, 10, 5));
    out += &format!(
        "  CDvis ={}     CDind ={}\n",
        f(v.cdv, 10, 5),
        f(v.cdi, 10, 7)
    );
    out += &format!(
        "  CLff  ={}     CDff  ={}    | Trefftz\n",
        f(v.clff, 10, 5),
        f(v.cdff, 10, 7)
    );
    out += &format!(
        "  CYff  ={}         e ={}    | Plane  \n",
        f(v.cyff, 10, 5),
        f(v.e, 10, 4)
    );
    for list in [controls, designs] {
        out += "\n";
        for (name, value) in list {
            out += &format!("   {}={}\n", byte_field(name, 16), f(*value, 10, 5));
        }
    }
    out += RULE;
    out += "\n";
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fields_are_padded_or_cut_by_bytes() {
        assert_eq!(byte_field("flap", 6), "flap  ");
        assert_eq!(byte_field("", 3), "   ");
        assert_eq!(byte_field("elevator", 4), "elev");
        assert_eq!(byte_field("aileró", 7), "aileró");
        // The two-byte letter would be split: it is left out whole.
        assert_eq!(byte_field("aileró", 6), "ailer ");
        assert_eq!(byte_field("aileró", 6).len(), 6);
    }

    #[test]
    fn the_axis_line_is_fifty_bytes() {
        let standard = axis_type(AxisOptions::default());
        assert_eq!(
            standard.trim_end(),
            "Standard axis orientation,  X fwd, Z down"
        );
        assert_eq!(standard.len(), 50);
        let geometric = axis_type(AxisOptions {
            standard_axes: false,
            ..AxisOptions::default()
        });
        assert_eq!(
            geometric,
            format!("{:50}", "Geometric axis orientation,  X aft, Z up")
        );
    }

    fn header() -> TotalForceHeader<'static> {
        TotalForceHeader {
            title: "Test",
            n_surfaces: 1,
            n_strips: 2,
            n_vortices: 3,
            refs: References {
                sref: 1.0,
                cref: 1.0,
                bref: 1.0,
            },
            xyz_ref: [0.0; 3],
            axes: AxisOptions::default(),
            run_title: "case",
        }
    }

    #[test]
    fn empty_lists_still_get_their_blank_lines() {
        let text = total_forces_text(&header(), &TotalForceValues::default(), &[], &[]);
        assert!(text.ends_with(&format!("| Plane  \n\n\n{RULE}\n")));
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines.len(), 31);
        assert_eq!(lines[3], format!(" Configuration: {:60}", "Test"));
        assert_eq!(lines[13], format!(" Run case: {:40}", "case"));
    }

    #[test]
    fn each_control_and_design_gets_a_line() {
        let text = total_forces_text(
            &header(),
            &TotalForceValues::default(),
            &[("flap", 1.5), ("aileron", -0.0)],
            &[("twist", 2.25)],
        );
        assert!(text.contains(
            "| Plane  \n\n   flap            =   1.50000\n   aileron         =  -0.00000\n\n   twist           =   2.25000\n ----"
        ));
    }
}
