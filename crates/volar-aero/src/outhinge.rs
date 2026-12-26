//! The hinge-moment table of AVL's `HM` command (`OUTHINGE` in
//! aoutput.f), as the text AVL prints.

use volar_io::fortran_fmt::{fortran_f, fortran_g};

use crate::outtot::byte_field;
use crate::sfforc::References;

/// One line of the table.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HingeRow<'a> {
    /// The control's name (`DNAME`, at most 16 bytes in AVL).
    pub name: &'a str,
    /// `CHINGE`: the hinge moment over `SREF*CREF` and the dynamic
    /// pressure (see [`crate::hinge_moments`]).
    pub chinge: f64,
    /// `DELCON`: the control's deflection, in degrees.
    pub deflection: f64,
}

/// The rule above and below the table.
const RULE: &str = " ---------------------------------------------------------------";

/// The dimensional hinge moment `CHINGE*QUE*SREF*CREF`, `None` when
/// density and velocity are both exactly 1 (AVL then prints no moments:
/// the run case has no units).
// Ported from AVL 3.52 aoutput.f: OUTHINGE (HMOM)
#[must_use]
pub fn hinge_moment_dimensional(
    chinge: f64,
    refs: References,
    density: f64,
    velocity: f64,
) -> Option<f64> {
    let dimensional = !(density == 1.0 && velocity == 1.0);
    dimensional.then(|| {
        let que = 0.5 * density * velocity.powi(2);
        chinge * que * refs.sref * refs.cref
    })
}

/// OUTHINGE's text: one line per control with `Chinge`, the deflection
/// and, unless the run case's `density` and `velocity` are both 1, the
/// moment `Chinge * (density velocity^2 / 2) * Sref * Cref`. Lines end
/// with a line feed and keep the blanks Fortran's `G12.4` leaves at the
/// end of a number.
// Ported from AVL 3.52 aoutput.f: OUTHINGE
#[must_use]
pub fn hinge_table(refs: References, rows: &[HingeRow], density: f64, velocity: f64) -> String {
    let dimensional = hinge_moment_dimensional(0.0, refs, density, velocity).is_some();
    let mut out = String::new();
    out += RULE;
    out += "\n Control Hinge Moments\n";
    out += &format!(
        " (referred to    Sref ={}   Cref ={})\n",
        fortran_g(refs.sref, 12, 4),
        fortran_f(refs.cref, 10, 4)
    );
    out += "\n Control          Chinge      Deflection";
    if dimensional {
        out += "   Moment(N-m)";
    }
    out += "\n ---------------- ----------- -----------";
    if dimensional {
        out += "- -------------";
    }
    out += "\n";
    for row in rows {
        out += &format!(
            " {}{}   {}",
            byte_field(row.name, 16),
            fortran_g(row.chinge, 12, 4),
            fortran_g(row.deflection, 12, 4)
        );
        if let Some(moment) = hinge_moment_dimensional(row.chinge, refs, density, velocity) {
            out += &format!("   {}", fortran_g(moment, 12, 4));
        }
        out += "\n";
    }
    out += RULE;
    out += "\n";
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const REFS: References = References {
        sref: 9.0,
        cref: 0.9,
        bref: 10.0,
    };

    #[test]
    fn names_fill_sixteen_bytes() {
        assert_eq!(byte_field("flap", 16), "flap            ");
        assert_eq!(byte_field("", 16), " ".repeat(16));
        assert_eq!(byte_field("exactly16bytes!!", 16), "exactly16bytes!!");
        assert_eq!(byte_field("seventeen bytes!!", 16), "seventeen bytes!");
        // AVL counts bytes: a two-byte letter leaves one blank less.
        assert_eq!(byte_field("aileró", 16), "aileró         ");
        assert_eq!(byte_field("aileró", 16).len(), 16);
        // A character that would be split is left out whole.
        assert_eq!(byte_field("fifteen bytes..é", 16), "fifteen bytes.. ");
    }

    #[test]
    fn the_moment_column_needs_units() {
        // QUE = 0.5 * 0.2 * 30^2 = 90; moment = Chinge * 90 * 9 * 0.9.
        assert_eq!(
            hinge_moment_dimensional(-0.5, REFS, 0.2, 30.0),
            Some(-0.5 * (0.5 * 0.2 * 900.0) * 9.0 * 0.9)
        );
        assert_eq!(hinge_moment_dimensional(-0.5, REFS, 1.0, 1.0), None);
        // Only both being exactly 1 drops the column.
        assert!(hinge_moment_dimensional(-0.5, REFS, 1.0, 2.0).is_some());
        assert!(hinge_moment_dimensional(-0.5, REFS, 2.0, 1.0).is_some());
        assert!(hinge_moment_dimensional(-0.5, REFS, 1.0, 1.0f64.next_up()).is_some());
        // AVL's default run case has density 1 and velocity 0: a column of zeros.
        assert_eq!(hinge_moment_dimensional(-0.5, REFS, 1.0, 0.0), Some(-0.0));
    }

    #[test]
    fn a_table_without_controls_is_the_frame_alone() {
        let text = hinge_table(REFS, &[], 1.0, 0.0);
        let want = [
            " ---------------------------------------------------------------",
            " Control Hinge Moments",
            " (referred to    Sref =   9.000       Cref =    0.9000)",
            "",
            " Control          Chinge      Deflection   Moment(N-m)",
            " ---------------- ----------- ------------ -------------",
            " ---------------------------------------------------------------",
            "",
        ]
        .join("\n");
        assert_eq!(text, want);
    }

    #[test]
    fn one_line_per_control_with_fortrans_numbers() {
        let rows = [
            HingeRow {
                name: "flap",
                chinge: -7.06e-3,
                deflection: 0.0,
            },
            HingeRow {
                name: "elevator",
                chinge: -1.319e-3,
                deflection: 8.499,
            },
        ];
        let text = hinge_table(REFS, &rows, 1.0, 1.0);
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines.len(), 9);
        assert_eq!(lines[4], " Control          Chinge      Deflection");
        assert_eq!(lines[5], " ---------------- ----------- -----------");
        assert_eq!(lines[6], " flap             -0.7060E-02      0.000    ");
        assert_eq!(lines[7], " elevator         -0.1319E-02      8.499    ");
        assert_eq!(lines[8], RULE);
        assert!(text.ends_with('\n'));
        // With units each line gets the moment after three more blanks.
        let text = hinge_table(REFS, &rows, 0.2, 30.0);
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(
            lines[6],
            " flap             -0.7060E-02      0.000         -5.147    "
        );
    }
}
