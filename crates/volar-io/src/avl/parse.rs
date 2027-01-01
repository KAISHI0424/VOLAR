//! Parser for `.avl` files.

use super::bodies::Unusable;
use crate::lexer::{LexError, Line};
use crate::userio::{Item, ReadError, read_items};

use super::model::{fortran_count, range_is_full};
use super::{
    Airfoil, AirfoilSpec, AvlFile, Body, BodyFile, BodySection, CdCl, Control, Design, DroppedBody,
    Header, Section, SpanSpacing, Surface, VortexCore, Warning,
};

/// Cursor over the significant lines of a file.
#[derive(Debug)]
pub(crate) struct Lines<'a> {
    lines: Vec<Line<'a>>,
    pos: usize,
    /// Number of the last line of the file (1 for an empty file), for
    /// errors at end of file.
    last_line: usize,
}

impl<'a> Lines<'a> {
    pub(crate) fn new(src: &'a str) -> Self {
        Self::new_in(src, true)
    }

    /// The lines of `src` read as UTF-8 (`latin1` false) or Latin-1, cut at
    /// AVL's byte positions ([`crate::lexer::significant_lines_in`]).
    pub(crate) fn new_in(src: &'a str, latin1: bool) -> Self {
        Lines {
            lines: crate::lexer::significant_lines_in(src, latin1).collect(),
            pos: 0,
            last_line: crate::lexer::records(src).count().max(1),
        }
    }

    /// The next line, or an error naming `what` was expected if the file ended.
    pub(crate) fn next_or(&mut self, what: &str) -> Result<Line<'a>, LexError> {
        let l = self.lines.get(self.pos).copied().ok_or_else(|| LexError {
            line: self.last_line,
            column: 1,
            message: format!("file ended; expected {what}"),
        })?;
        self.pos += 1;
        Ok(l)
    }

    /// The next line without consuming it.
    pub(crate) fn peek(&self) -> Option<Line<'a>> {
        self.lines.get(self.pos).copied()
    }

    /// Consume the line returned by [`Lines::peek`].
    pub(crate) fn advance(&mut self) {
        self.pos += 1;
    }

    /// The lines not read yet.
    pub(crate) fn rest(&self) -> &[Line<'a>] {
        &self.lines[self.pos.min(self.lines.len())..]
    }
}

/// The inline coordinates after an `AIRFOIL` keyword, read exactly as AVL
/// reads them: `GETFLT` with `N = 2` on each following line, until a line
/// with fewer than two fields, or one that is not a number, or the end of
/// the file. That line is not part of the airfoil; AVL reads it as the
/// next keyword. So `lines[points.len()]`, if any, is the next keyword line.
///
/// A null field (`1,,`, `3*`, a field after `/`) keeps the value of the
/// same coordinate on an earlier line of the block, as AVL's `RINPUT` array
/// does. On the first line there is no such value in the block (AVL would
/// use whatever an earlier keyword left in `RINPUT`), so that is an error,
/// as is a line on which AVL's `READ` runs past the end (`1 ,`).
///
/// AVL stops with "Airfoil array overflow" when the block has
/// [`AVL_MAX_POINTS`](crate::coords::AVL_MAX_POINTS) points or more (its
/// loop index passes `IBX` at the terminating line); VOLAR reads them all and
/// the parser warns.
// Ported from AVL 3.52 ainput.f: INPUT (AIRF coordinate loop, lines 756-775)
pub fn airfoil_points(lines: &[Line<'_>]) -> Result<Vec<[f64; 2]>, LexError> {
    let mut points = Vec::new();
    let mut rinput: [Option<f64>; 2] = [None, None];
    for l in lines {
        let fields = match crate::userio::getflt_fields(l.text, 2) {
            Ok(f) if f.len() == 2 => f,
            // ERROR or NINPUT < 2: the airfoil ends here.
            Ok(_) | Err(crate::userio::GetfltError::NotANumber { .. }) => break,
            Err(e @ crate::userio::GetfltError::PastEnd { column, .. }) => {
                return Err(LexError {
                    line: l.number,
                    column: l.column_at(column),
                    message: format!("AVL stops with a Fortran runtime error here: {e}"),
                });
            }
        };
        for (slot, f) in rinput.iter_mut().zip(&fields) {
            if f.value.is_some() {
                *slot = f.value;
            } else if slot.is_none() {
                return Err(LexError {
                    line: l.number,
                    column: l.column_at(f.column),
                    message: "empty field: AVL would keep a value from an earlier line here"
                        .to_string(),
                });
            }
        }
        points.push([rinput[0].unwrap(), rinput[1].unwrap()]);
    }
    Ok(points)
}

/// Read the header lines (title through the optional `CDp` line).
// Ported from AVL 3.52 ainput.f: INPUT (header part)
pub(crate) fn header(
    lines: &mut Lines<'_>,
    latin1: bool,
    warnings: &mut Vec<Warning>,
) -> Result<Header, LexError> {
    let title = fortran_name(
        &lines.next_or("the configuration title")?,
        TITLE_LENGTH,
        latin1,
        "the title",
        warnings,
    );
    let mach = lines.next_or("the Mach number")?.read(&[Item::Real])?[0];

    let sym =
        lines
            .next_or("iYsym iZsym Zsym")?
            .read(&[Item::Integer, Item::Integer, Item::Real])?;
    // Integer items are exact whole numbers within the i32 range.
    let (iysym, izsym, zsym) = (sym[0] as i32, sym[1] as i32, sym[2]);

    let r = lines.next_or("Sref Cref Bref")?.read(&[Item::Real; 3])?;
    let x = lines.next_or("Xref Yref Zref")?.read(&[Item::Real; 3])?;

    // The CDp line is optional: AVL tries READ (LINE,*,ERR=8) CDREF0, and a
    // line that does not start with a number is the first keyword.
    let cdp = match lines.peek() {
        Some(l) => match read_items(l.text, &[Item::Real]) {
            Ok(_) => {
                let v = l.read(&[Item::Real])?;
                lines.advance();
                Some(v[0])
            }
            Err(ReadError::NotANumber { .. } | ReadError::NotAnInteger { .. }) => None,
            Err(e) => return Err(l.read_error(&e)),
        },
        None => None,
    };

    Ok(Header {
        title,
        mach,
        iysym,
        izsym,
        zsym,
        sref: r[0],
        cref: r[1],
        bref: r[2],
        xyz_ref: [x[0], x[1], x[2]],
        cdp,
        core: None,
    })
}

/// The entity that keywords currently apply to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Active {
    None,
    Surface(usize),
    Body(usize),
}

/// The placement fields shared by surfaces and bodies.
struct Placement<'a> {
    y_duplicate: &'a mut Option<f64>,
    scale: &'a mut [f64; 3],
    translate: &'a mut [f64; 3],
    angle_deg: &'a mut f64,
}

fn placement<'a>(
    surfaces: &'a mut [Surface],
    bodies: &'a mut [Body],
    active: Active,
) -> Option<Placement<'a>> {
    match active {
        Active::Surface(i) => {
            let s = &mut surfaces[i];
            Some(Placement {
                y_duplicate: &mut s.y_duplicate,
                scale: &mut s.scale,
                translate: &mut s.translate,
                angle_deg: &mut s.angle_deg,
            })
        }
        Active::Body(i) => {
            let b = &mut bodies[i];
            Some(Placement {
                y_duplicate: &mut b.y_duplicate,
                scale: &mut b.scale,
                translate: &mut b.translate,
                angle_deg: &mut b.angle_deg,
            })
        }
        Active::None => None,
    }
}

/// AVL stops when it builds a surface with fewer than 2 sections (when the
/// next `SURFACE`, `BODY`, `EOF` or the end of the file closes it). The
/// error names the surface's `Nchordwise` line.
// Ported from AVL 3.52 amake.f: MAKESURF ('*** Need at least 2 sections per surface.', STOP)
fn check_section_count(surfaces: &[Surface], active: Active) -> Result<(), LexError> {
    let Active::Surface(i) = active else {
        return Ok(());
    };
    let s = &surfaces[i];
    if s.sections.len() < 2 {
        return Err(LexError {
            line: s.line,
            column: 1,
            message: format!(
                "surface '{}' has {} section{}, AVL needs at least 2; AVL 3.52 prints \
                 \"*** Need at least 2 sections per surface.\" and stops",
                s.name,
                s.sections.len(),
                if s.sections.len() == 1 { "" } else { "s" }
            ),
        });
    }
    Ok(())
}

/// The strips that a surface asks for: its own `Nspanwise`, or without one
/// (none, or 0) its sections' `Nspan` but the last one's.
#[must_use]
pub fn asked_strips(s: &Surface) -> i64 {
    let of = |p: &Option<SpanSpacing>| p.as_ref().map_or(0, |p| i64::from(p.n_span));
    match of(&s.span) {
        0 => {
            let intervals = s.sections.len().saturating_sub(1);
            s.sections[..intervals].iter().map(|c| of(&c.span)).sum()
        }
        n => n,
    }
}

/// The warning for a surface built with [`SPAN_VORTEX_LIMIT`] strips (T3409):
/// AVL's edges and control points lie one after the other in its memory, and
/// with that many the last edge overwrites the first control point.
// Ported from AVL 3.52 amake.f: MAKESURF (YPT(KSMAX), YCP(KSMAX))
fn misplaced_strip_warning(s: &Surface) -> Option<Warning> {
    let full = s.n_chord > 0 && asked_strips(s) >= i64::from(SPAN_VORTEX_LIMIT);
    full.then(|| {
        Warning::new(
            s.line,
            format!(
                "surface '{}': with {SPAN_VORTEX_LIMIT} strips AVL 3.52 and VOLAR put the first \
                 one's control point at the other end, which spoils the loads; use {} or fewer",
                s.name,
                SPAN_VORTEX_LIMIT - 1
            ),
        )
    })
}

/// AVL stops when it builds a surface that has no surface-level
/// `Nspanwise` (none, or 0) and whose sections' `Nspan` (all but the last
/// section's) add up to more than [`SPAN_VORTEX_LIMIT`]. It builds the
/// surface when the next `SURFACE`, `BODY`, `EOF` or the end of the file
/// closes it. The error names the surface's `Nchordwise` line.
// Ported from AVL 3.52 amake.f: MAKESURF ('*** MAKESURF: Array overflow. Increase KSMAX to', STOP)
fn check_section_spans(surfaces: &[Surface], active: Active) -> Result<(), LexError> {
    let Active::Surface(i) = active else {
        return Ok(());
    };
    let s = &surfaces[i];
    if s.span.as_ref().map_or(0, |p| p.n_span) != 0 {
        return Ok(());
    }
    let total = asked_strips(s);
    if total > i64::from(SPAN_VORTEX_LIMIT) {
        return Err(LexError {
            line: s.line,
            column: 1,
            message: format!(
                "surface '{}': its sections' Nspanwise add up to {total}, over AVL's limit \
                 of {SPAN_VORTEX_LIMIT}; AVL 3.52 prints \"*** MAKESURF: Array overflow. \
                 Increase KSMAX to{total:>12}\" and stops",
                s.name
            ),
        });
    }
    Ok(())
}

/// A negative section `Nspan` (as AVL reads it, `INT(x + 0.001)`, so -1
/// is 0 and -5 is -4) on any
/// section but the last of a surface without a surface-level `Nspanwise`
/// (none, or 0). AVL then builds the strips by stepping its strip counter
/// backwards and writing outside its arrays; it loads the file, but its
/// strips are not those of the file (scenarios in `nspan-negative/`). VOLAR
/// refuses the surface instead, naming the first such section's line.
// VOLAR's own check (AVL 3.52 amake.f: MAKESURF lines 127-149 take NVINT < 0)
fn check_negative_section_spans(surfaces: &[Surface], active: Active) -> Result<(), LexError> {
    let Active::Surface(i) = active else {
        return Ok(());
    };
    let s = &surfaces[i];
    if s.span.as_ref().map_or(0, |p| p.n_span) != 0 {
        return Ok(());
    }
    let n = s.sections.len();
    for c in &s.sections[..n.saturating_sub(1)] {
        if let Some(p) = c.span.as_ref().filter(|p| p.n_span < 0) {
            return Err(LexError {
                line: c.line,
                column: 1,
                message: format!(
                    "surface '{}': section Nspan is negative (AVL reads {}); AVL 3.52 then \
                     writes its strips outside its arrays, so VOLAR refuses it",
                    s.name, p.n_span
                ),
            });
        }
    }
    Ok(())
}

/// AVL refuses to mirror a body that lies on the mirror plane itself.
/// It checks this when the body is closed by a new `BODY` or the end of file.
// Ported from AVL 3.52 ainput.f: INPUT ('Cannot duplicate body on symmetry plane')
fn check_body_duplicate(bodies: &[Body], active: Active, line: usize) -> Result<(), LexError> {
    if let Active::Body(i) = active {
        let b = &bodies[i];
        if b.y_duplicate == Some(0.0) && b.translate[1] == 0.0 {
            return Err(LexError {
                line,
                column: 1,
                message: format!("cannot duplicate body '{}' on the symmetry plane", b.name),
            });
        }
    }
    Ok(())
}

/// Most bodies AVL's arrays hold, images included (`NBMAX` in `ADIMEN.INC`).
pub const BODY_LIMIT: usize = 20;

/// Most body source-line nodes AVL's arrays hold over all bodies (`NLMAX`
/// in `ADIMEN.INC`).
pub const BODY_NODES_TOTAL_LIMIT: i32 = 500;

/// AVL's message when a body or its image would bring the body nodes to
/// `n`, over [`BODY_NODES_TOTAL_LIMIT`], as MAKEBODY and BDUPL print it.
pub fn nlmax_overflow_message(n: i32) -> String {
    format!("*** MAKEBODY: Array overflow. Increase NLMAX to{n:>12}")
}

/// The body nodes AVL adds for `b` (`NLNODE`): MAKEBODY writes `NVB` nodes
/// (`Nbody` cut to [`BODY_NODE_LIMIT`]), and BDUPL writes `NVB + 1` for the
/// image (one stray node after it).
// Ported from AVL 3.52 amake.f: MAKEBODY (DO IVB = 1, NVB: NLNODE = NLNODE + 1)
fn body_nodes(b: &Body) -> i32 {
    let nvb = b.n_body.min(BODY_NODE_LIMIT);
    nvb.max(0)
        + if b.y_duplicate.is_some() {
            (nvb + 1).max(0)
        } else {
            0
        }
}

/// AVL's `BDUPL` message when a `YDUPLICATE` body image would be body
/// [`BODY_LIMIT`] + 1, as AVL prints it.
pub fn bdupl_body_overflow_message() -> String {
    format!("BDUPL: Body array overflow. Increase NBMAX currently {BODY_LIMIT:>12}")
}

/// What AVL does with the active body when a `SURFACE`, `BODY`, `EOF` line
/// or the end of the file closes it (after the symmetry-plane check, where
/// AVL makes one): its body count `NBODY` counts the bodies kept so far and
/// their images. INPUT keeps a body past [`BODY_LIMIT`] (it builds it over
/// body 20, `IBODY = MIN(NBODY, NBMAX)`), and AVL then crashes when it runs
/// a case: a warning on the first such body. `BDUPL` stops when the body's
/// image would go past the limit.
// Ported from AVL 3.52 ainput.f: INPUT (IBODY = MIN(NBODY, NBMAX))
// Ported from AVL 3.52 amake.f: BDUPL (IF(NNI.GT.NBMAX) ... STOP, IF(NLNODE+NVB.GT.NLMAX) ... STOP)
// Ported from AVL 3.52 amake.f: MAKEBODY (IF(NLNODE+NVB.GT.NLMAX) ... STOP)
fn close_body(
    bodies: &[Body],
    active: Active,
    line: usize,
    warnings: &mut Vec<Warning>,
) -> Result<(), LexError> {
    let Active::Body(i) = active else {
        return Ok(());
    };
    let b = &bodies[i];
    let nbody = i
        + 1
        + bodies[..i]
            .iter()
            .filter(|b| b.y_duplicate.is_some())
            .count();
    if nbody == BODY_LIMIT + 1 {
        crate::warning::insert_in_line_order(
            warnings,
            Warning {
                line: b.line,
                message: format!(
                    "body '{}' is body {nbody}, past AVL's {BODY_LIMIT}-body arrays: AVL 3.52 \
                     builds it over body {BODY_LIMIT} and crashes when it runs a case",
                    b.name
                ),
            },
        );
    }
    // MAKEBODY: IF(NLNODE+NVB.GT.NLMAX) ... STOP.
    let nlnode: i32 = bodies[..i].iter().map(body_nodes).sum();
    let nvb = b.n_body.min(BODY_NODE_LIMIT);
    let total_stop = |n: i32, what: &str| LexError {
        line,
        column: 1,
        message: format!(
            "body '{}'{what} would bring AVL's body nodes to {n}, over its limit of \
             {BODY_NODES_TOTAL_LIMIT}; AVL 3.52 prints \"{}\" and stops",
            b.name,
            nlmax_overflow_message(n)
        ),
    };
    if nlnode + nvb > BODY_NODES_TOTAL_LIMIT {
        return Err(total_stop(nlnode + nvb, ""));
    }
    if b.y_duplicate.is_some() && nbody >= BODY_LIMIT {
        return Err(LexError {
            line,
            column: 1,
            message: format!(
                "body '{}': its YDUPLICATE image would be body {}, over AVL's limit of \
                 {BODY_LIMIT} bodies; AVL 3.52 prints \"{}\" and stops",
                b.name,
                nbody + 1,
                bdupl_body_overflow_message()
            ),
        });
    }
    if b.y_duplicate.is_some() {
        // BDUPL: the same check for the image's NVB nodes, then NVB + 1
        // written.
        let after = nlnode + nvb.max(0);
        if after + nvb > BODY_NODES_TOTAL_LIMIT {
            return Err(total_stop(after + nvb, ": its YDUPLICATE image"));
        }
        let written = nlnode + body_nodes(b);
        if written > BODY_NODES_TOTAL_LIMIT {
            crate::warning::insert_in_line_order(
                warnings,
                Warning {
                    line: b.line,
                    message: format!(
                        "body '{}' brings AVL's body nodes to {written}, over its \
                         {BODY_NODES_TOTAL_LIMIT}-node arrays: AVL 3.52's BDUPL checks its \
                         image's nodes but writes one more, past its arrays without a check, so \
                         its results for this file can't be trusted",
                        b.name
                    ),
                },
            );
        }
    }
    Ok(())
}

/// Parse a whole `.avl` file.
///
/// Follows AVL's `INPUT` routine: keywords are matched on four letters, a keyword
/// that is unknown or has no surface or body to apply to is skipped with a
/// [`Warning`], and reading stops at the end of the file or at an `EOF` line.
///
/// Body shape files are not read, so every body is kept; AVL drops a body
/// whose `BFILE` it can't use (see [`parse_avl_reading`] and
/// [`super::body_shapes`]).
// Ported from AVL 3.52 ainput.f: INPUT (keyword loop)
pub fn parse_avl(src: &str) -> Result<AvlFile, LexError> {
    parse(src, None, None, None, false, &mut Printed::default())
}

/// Parse a whole `.avl` file as [`parse_avl`] does, reading each `BFILE` and
/// `AFILE` file when its line comes, as AVL does. `read` returns a file's
/// text, or an error message if it can't be read; names are passed as
/// written.
///
/// An airfoil file AVL can't use (it can't be opened, has a bad number, or
/// has no points) gives a warning on its file-name line and leaves the
/// section with no airfoil, AVL's zero camber. One AVL crashes or hangs on
/// (an empty file, a name line only, a single point) is an error.
///
/// A body whose file can't be used is dropped at once, with a warning on the
/// file-name line, and the lines after it up to the next `SURFACE` or `BODY`
/// are misplaced, as in AVL (which also skips its symmetry checks for the
/// dropped body). Unlike AVL, a file that can't be opened or read always
/// drops the body; AVL keeps it if the previous file had more than 2 points,
/// and builds it from that file's points.
// Ported from AVL 3.52 ainput.f: INPUT (BFILE: IF(NB.LE.2) NBODY = NBODY - 1, IBODY = 0)
pub fn parse_avl_reading(
    src: &str,
    mut read: impl FnMut(&str) -> Result<String, String>,
) -> Result<AvlFile, LexError> {
    parse(
        src,
        Some(&mut read),
        None,
        None,
        false,
        &mut Printed::default(),
    )
}

/// [`parse_avl_reading`] with the files read from disk, relative to `dir`
/// (the folder of the `.avl` file) unless a name is absolute.
pub fn parse_avl_in(src: &str, dir: &std::path::Path) -> Result<AvlFile, LexError> {
    parse_avl_reading(src, |name| crate::text::read_shape_file(dir, name))
}

/// [`parse_avl_in`] with one more check of each surface when AVL builds it
/// (when the next `SURFACE`, `BODY`, `EOF` or the end of the file closes
/// it), after the parser's own: `check` returns the error AVL stops with,
/// if any. AVL stops while it reads, so such an error comes before any
/// error on a later line, as in AVL. (`volar check` passes the spanwise
/// check of `volar_geom::input`, which needs the geometry crate.)
pub fn parse_avl_in_checking(
    src: &str,
    dir: &std::path::Path,
    mut check: impl FnMut(&Surface) -> Result<(), LexError>,
) -> Result<AvlFile, LexError> {
    let mut read = |name: &str| crate::text::read_shape_file(dir, name);
    parse(
        src,
        Some(&mut read),
        Some(&mut check),
        None,
        false,
        &mut Printed::default(),
    )
}

/// [`parse_avl_in_checking`] on a file's bytes, read as AVL reads them
/// (see [`crate::text`]): UTF-8 text as before, with the non-ASCII warning,
/// and any other text as Latin-1, one character per byte, so every column
/// limit cuts names where AVL does. A Latin-1 file gets no non-ASCII
/// warning, since its columns count bytes as AVL's do.
// Ported from AVL 3.52 ainput.f: INPUT (reads bytes: CHARACTER*80 LINE)
pub fn parse_avl_bytes_in_checking(
    bytes: &[u8],
    dir: &std::path::Path,
    check: impl FnMut(&Surface) -> Result<(), LexError>,
) -> Result<AvlFile, LexError> {
    parse_avl_bytes_with(bytes, dir, check, |_| Ok(Vec::new()))
}

/// [`parse_avl_bytes_in_checking`] with one more hook, `shape`, called on
/// each airfoil (`AIRFOIL`, or an `AFILE` AVL uses) and body shape (a
/// `BFILE` AVL uses) when its line comes, where AVL samples it with
/// `GETCAM`. `shape` returns the warnings AVL would print for it, or the
/// error AVL stops (or hangs) with. (`volar check` passes
/// `volar_geom::input::check_shape`, which needs the geometry crate.)
pub fn parse_avl_bytes_with(
    bytes: &[u8],
    dir: &std::path::Path,
    surface: impl FnMut(&Surface) -> Result<(), LexError>,
    shape: impl FnMut(&ShapePoints<'_>) -> Result<Vec<Warning>, LexError>,
) -> Result<AvlFile, LexError> {
    parse_avl_bytes_printing(bytes, dir, surface, shape).map(|(file, ..)| file)
}

/// [`parse_avl_bytes_with`] with the text AVL prints while it reads the
/// file (T1056), as its bytes: from the ` Configuration:` line to the last
/// surface or body it builds, before the summary of counts. The names are
/// the file's own bytes, padded with blanks to AVL's lengths. The messages
/// of `GETCAM` are those the warnings of `shape` quote (`AVL 3.52 prints
/// "..."`, T2787). The array limits AVL stops at, and VOLAR does not, are
/// not in it. The warning names the first line
/// where the text is not AVL's: a `BFILE` that can't be opened or read but
/// whose body AVL keeps, with the points it read last (see
/// [`super::body_shapes`]), or a line AVL prints with a part of a UTF-8
/// character at its end.
///
/// # Errors
/// As [`parse_avl_bytes_with`].
pub fn parse_avl_bytes_printing(
    bytes: &[u8],
    dir: &std::path::Path,
    mut surface: impl FnMut(&Surface) -> Result<(), LexError>,
    mut shape: impl FnMut(&ShapePoints<'_>) -> Result<Vec<Warning>, LexError>,
) -> Result<(AvlFile, Vec<u8>, Option<Warning>), LexError> {
    let decoded = crate::text::decode(bytes);
    let mut read = |name: &str| crate::text::read_shape_file(dir, name);
    let mut printed = Printed {
        latin1: decoded.latin1,
        ..Printed::default()
    };
    let file = parse(
        &decoded.text,
        Some(&mut read),
        Some(&mut surface),
        Some(&mut shape),
        decoded.latin1,
        &mut printed,
    )?;
    Ok((file, printed.text, printed.differs))
}

/// Gives `file`, read from these `bytes` of UTF-8 text in the folder `dir`,
/// the names AVL keeps when it cuts one of them inside a character (T3209):
/// the title and the names of the surfaces, bodies, controls and design
/// variables, with a character for each byte, so that the first bytes of the
/// character AVL cuts, which are not text, stand in them too. The names of
/// the airfoil and body files stay text.
///
/// `false`, and `file` as it was, when AVL cuts no name so or the bytes are
/// not UTF-8 (their names have a character per byte already).
// Ported from AVL 3.52 ainput.f: INPUT (TITLE = LINE(1:NLINE), STITLE(NSURF) = LINE(1:NLINE), ...)
pub fn keep_cut_names(file: &mut AvlFile, bytes: &[u8], dir: &std::path::Path) -> bool {
    if bytes.is_ascii() || std::str::from_utf8(bytes).is_err() {
        return false;
    }
    let text: String = bytes.iter().map(|&b| char::from(b)).collect();
    let mut read = |name: &str| {
        let name = crate::text::latin1_bytes(name).and_then(|b| String::from_utf8(b).ok());
        crate::text::read_shape_file(dir, &name.unwrap_or_default())
    };
    let printed = &mut Printed::default();
    let Ok(mut kept) = parse(&text, Some(&mut read), None, None, true, printed) else {
        return false;
    };
    let not_text = |name: &mut String| {
        crate::text::latin1_bytes(name).is_some_and(|b| std::str::from_utf8(&b).is_err())
    };
    if !names_mut(&mut kept).into_iter().any(not_text) {
        return false;
    }
    let (to, from) = (names_mut(file), names_mut(&mut kept));
    if to.len() != from.len() {
        return false;
    }
    for (to, from) in to.into_iter().zip(from) {
        to.clone_from(from);
    }
    true
}

/// The title of `file` and the names of its surfaces, controls, design
/// variables and bodies.
pub fn names_mut(file: &mut AvlFile) -> Vec<&mut String> {
    let mut all = vec![&mut file.header.title];
    for s in &mut file.surfaces {
        all.push(&mut s.name);
        for section in &mut s.sections {
            all.extend(section.controls.iter_mut().map(|c| &mut c.name));
            all.extend(section.designs.iter_mut().map(|d| &mut d.name));
        }
    }
    all.extend(file.bodies.iter_mut().map(|b| &mut b.name));
    all
}

/// The text AVL's INPUT prints while it reads a file
/// ([`parse_avl_bytes_printing`]).
#[derive(Default)]
struct Printed {
    text: Vec<u8>,
    /// The file is read as Latin-1: one byte per character.
    latin1: bool,
    /// The active surface's (`true`) or body's name, blank-padded to AVL's
    /// 40 bytes, for its image's name.
    active: Option<(bool, Vec<u8>)>,
    /// `NB`: how many points AVL read last.
    points: usize,
    /// The lines AVL cuts inside a UTF-8 character.
    split: Vec<Warning>,
    /// The first line on which AVL prints something else.
    differs: Option<Warning>,
}

/// AVL's `LINE(1:NLINE)`: the stripped line up to its first `!` (blanks
/// before the `!` stay, unlike in [`Line::text`]).
// Ported from AVL 3.52 ainput.f: RDLINE (KEXL = INDEX(LINE(1:NLINE),'!'))
fn nline<'a>(line: &Line<'a>) -> &'a str {
    match line.full.find('!') {
        Some(k) if k > 0 => &line.full[..k],
        _ => line.full,
    }
}

impl Printed {
    fn bytes(&self, text: &str) -> Vec<u8> {
        match crate::text::latin1_bytes(text).filter(|_| self.latin1) {
            Some(b) => b,
            None => text.as_bytes().to_vec(),
        }
    }

    fn put(&mut self, text: &str) {
        let b = self.bytes(text);
        self.text.extend(b);
    }

    /// The line stored in a blank-padded `CHARACTER*len` variable.
    fn padded(&self, line: &Line<'_>, len: usize) -> Vec<u8> {
        let mut b = self.bytes(nline(line));
        b.resize(len, b' ');
        b
    }

    /// FORMAT 1001: ` Configuration: ` and TITLE(1:60).
    fn title(&mut self, line: &Line<'_>) {
        let title = self.padded(line, 60);
        self.put("\n Configuration: ");
        self.text.extend(title);
        self.put("\n");
    }

    fn building(&mut self, surface: bool, line: &Line<'_>) {
        let name = self.padded(line, NAME_LENGTH);
        self.put(if surface {
            "\n   Building surface: "
        } else {
            "\n   Building body: "
        });
        self.text.extend_from_slice(&name);
        self.put("\n");
        self.active = Some((surface, name));
    }

    /// AVL builds the active surface or body: the cut of a count over its
    /// arrays (MAKESURF, MAKEBODY), then the image.
    fn close(&mut self, surfaces: &[Surface], bodies: &[Body], active: Active) {
        let (cuts, image) = match active {
            Active::Surface(i) => {
                let s = &surfaces[i];
                (surface_limit_warnings(s, s.line), s.y_duplicate.is_some())
            }
            Active::Body(i) => {
                let b = &bodies[i];
                let cut = body_node_limit_warning(b.n_body, b.line);
                (cut.into_iter().collect(), b.y_duplicate.is_some())
            }
            Active::None => return,
        };
        self.quoted(&cuts);
        self.built(image);
    }

    /// The messages of AVL's that VOLAR's warnings quote: `AVL 3.52 prints
    /// "<message>"`, once or `<n> times`.
    fn quoted(&mut self, warnings: &[Warning]) {
        for w in warnings {
            let Some((_, rest)) = w.message.split_once("AVL 3.52 prints \"") else {
                continue;
            };
            let Some((message, after)) = rest.split_once('"') else {
                continue;
            };
            let mut words = after.split_whitespace();
            let n = match (words.next().map(str::parse::<usize>), words.next()) {
                (Some(Ok(n)), Some("time" | "times")) => n,
                _ => 1,
            };
            for _ in 0..n {
                self.put(&format!(" {message}\n"));
            }
        }
    }

    /// The active surface or body is built; `image` when its `YDUPLICATE`
    /// adds an image, whose name AVL prints.
    // Ported from AVL 3.52 amake.f: SDUPL, BDUPL (STITLE(NNI) = STITLE(NN)(1:K) // ' (YDUP)')
    fn built(&mut self, image: bool) {
        let Some((surface, name)) = self.active.take().filter(|_| image) else {
            return;
        };
        let k = name.iter().rposition(|&b| b != b' ').map_or(0, |k| k + 1);
        let mut full = [&name[..k], b" (YDUP)".as_slice()].concat();
        full.resize(NAME_LENGTH, b' ');
        self.put(if surface {
            "  \n   Building duplicate image-surface: "
        } else {
            "  \n   Building duplicate image-body: "
        });
        self.text.extend(full);
        self.put("\n");
    }

    /// `line` is about to be printed: AVL's text differs if it is cut inside
    /// a character.
    fn note_split(&mut self, line: &Line<'_>) {
        if self.differs.is_none() {
            self.differs = self.split.iter().find(|w| w.line == line.number).cloned();
        }
    }

    /// FORMAT 9000: `what`, the line's number and the line.
    fn at_line(&mut self, what: &str, line: &Line<'_>) {
        self.note_split(line);
        self.put(&format!(
            "\n {what}{:>5} ...\n {}\n",
            line.number,
            nline(line)
        ));
    }

    /// READBL's message about a file it can't open or read: the name up to
    /// its first blank, and the two characters after it.
    // Ported from AVL 3.52 airutil.f: READBL (NF = INDEX(FNAME,' ') + 1; WRITE 1050, 1100)
    fn readbl(&mut self, u: &Unusable, name: &str) {
        let Some(what) = u.readbl else { return };
        let mut b = self.bytes(name);
        b.resize(b.len() + 2, b' ');
        let first = b.iter().position(|&c| c == b' ').unwrap_or(b.len());
        self.put(&format!("\n File {what} error:  "));
        self.text.extend_from_slice(&b[..first + 2]);
        self.put("\n");
    }

    /// FORMAT 1700 or 1701: a `CDCL` polar in CL order.
    fn polar(&mut self, what: &str, polar: &CdCl) {
        let f = crate::fortran_fmt::fortran_f;
        let [neg, mid, pos] = polar.as_printed();
        let row = |cl: &str, cd: &str, p: [f64; 2]| {
            format!("     {cl} = {}  {cd} = {}\n", f(p[0], 8, 3), f(p[1], 10, 5))
        };
        let text = format!(
            "    Reading CD(CL) data for {what}\n{}{}{}",
            row("CLneg   ", "CD@CLneg", neg),
            row("CL@CDmin", "CDmin   ", mid),
            row("CLpos   ", "CD@CLpos", pos)
        );
        self.put(&text);
    }
}

/// Which kind of shape [`ShapePoints`] holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShapeKind {
    /// A section's `AIRFOIL` points or `AFILE` file.
    Airfoil,
    /// A body's `BFILE` file.
    Body,
}

/// A shape's points as AVL passes them to `GETCAM` while it reads the file;
/// see [`parse_avl_bytes_with`].
#[derive(Debug, Clone, PartialEq)]
pub struct ShapePoints<'a> {
    /// Airfoil or body.
    pub kind: ShapeKind,
    /// The line to name: the `AIRFOIL` keyword line, or the file-name line
    /// of an `AFILE` or `BFILE`.
    pub line: usize,
    /// The points, in the order AVL keeps them.
    pub points: &'a [[f64; 2]],
    /// The `X1 X2` range written after the keyword, if any.
    pub x_range: Option<[f64; 2]>,
}

impl ShapePoints<'_> {
    /// The x/c range AVL uses for an airfoil: the written range clamped to
    /// 0..1, or the whole airfoil (as [`super::AirfoilSpec::x_range_used`]).
    /// AVL ignores a body's range.
    pub fn x_range_used(&self) -> [f64; 2] {
        super::model::range_used(self.x_range)
    }
}

/// Checks a shape when it is read; see [`parse_avl_bytes_with`].
type ShapeCheck<'c> = &'c mut dyn FnMut(&ShapePoints<'_>) -> Result<Vec<Warning>, LexError>;

/// Checks a surface when it is closed; see [`parse_avl_in_checking`].
type SurfaceCheck<'c> = &'c mut dyn FnMut(&Surface) -> Result<(), LexError>;

/// What AVL's MAKESURF checks when it builds the active surface, in its
/// order: at least 2 sections, the section-Nspan sum, negative section Nspan
/// (VOLAR's), then `on_close`.
fn close_surface(
    surfaces: &mut [Surface],
    active: Active,
    closed_at: Option<usize>,
    on_close: &mut Option<SurfaceCheck<'_>>,
) -> Result<(), LexError> {
    check_section_count(surfaces, active)?;
    check_section_spans(surfaces, active)?;
    check_negative_section_spans(surfaces, active)?;
    if let Active::Surface(i) = active {
        surfaces[i].closed_at = closed_at;
        if let Some(check) = on_close.as_mut() {
            check(&surfaces[i])?;
        }
    }
    Ok(())
}

/// The warning for a coordinate file with more points than AVL's arrays
/// hold (`IBX`, [`crate::coords::AVL_MAX_POINTS`]): AVL's `READBL` stops on
/// it, VOLAR reads it all. (`GETCAM`'s own limit, 500, is never reached.)
// Ported from AVL 3.52 airutil.f: READBL (IF(IIB(N).GT.IBX) ... STOP)
fn file_points_warning(what: &str, name: &str, n: usize, line: usize) -> Warning {
    Warning {
        line,
        message: format!(
            "{what} file {name} has {n} points; AVL 3.52 stops on more than {} (\"*** READBL: \
             Too many airfoil points. Increase IBX to{n:>12}\"), VOLAR reads them all",
            crate::coords::AVL_MAX_POINTS
        ),
    }
}

/// [`file_points_warning`] for a read coordinate file, if it has too many
/// points.
fn too_many_points(
    what: &str,
    name: &str,
    c: &crate::coords::CoordinateFile,
    line: usize,
) -> Option<Warning> {
    c.exceeds_avl_limit()
        .then(|| file_points_warning(what, name, c.points.len(), line))
}

/// The warning for a coordinate file whose first point AVL misses
/// ([`crate::coords::CoordinateFile::mark_hides_point`]).
fn hidden_point(
    what: &str,
    name: &str,
    c: &crate::coords::CoordinateFile,
    line: usize,
) -> Option<Warning> {
    c.mark_hides_point.then(|| {
        Warning::new(
            line,
            format!(
                "{what} file {name} starts with a UTF-8 byte order mark, so AVL takes its first \
                 line of numbers for a name and leaves that point out: save it without one"
            ),
        )
    })
}

/// Reads a body shape file's text, or says why it can't.
type ReadFile<'r> = &'r mut dyn FnMut(&str) -> Result<String, String>;

/// Read an `AFILE` file as AVL does when its line comes: `Ok(Ok(file))`
/// when AVL uses it, `Ok(Err(warning))` when AVL falls back to its default
/// zero-camber airfoil (the file can't be opened, has a bad number, or has
/// no points: `READBL` returns `NBL = 0`), and an error where AVL stops or
/// hangs (a runtime error in `READBL`, or a single point, on which `GETCAM`
/// loops for ever).
// Ported from AVL 3.52 ainput.f: INPUT (AFIL: IF(NBL.EQ.0) 'Airfoil file not found')
fn check_airfoil_file(
    name: &str,
    line: usize,
    read: &mut dyn FnMut(&str) -> Result<String, String>,
) -> Result<Result<crate::coords::CoordinateFile, Unusable>, LexError> {
    let not_found = |why: String, readbl| {
        Ok(Err(Unusable {
            warning: Warning {
                line,
                message: format!(
                    "airfoil file not found: {name} ({why}); AVL 3.52 uses its default \
                     zero-camber airfoil"
                ),
            },
            readbl,
        }))
    };
    let refuse = |why: String| {
        Err(LexError {
            line,
            column: 1,
            message: format!("airfoil file {name}: {why}"),
        })
    };
    let text = match read(name) {
        Ok(t) => t,
        Err(e) => return not_found(format!("can't read it: {e}"), Some("OPEN")),
    };
    match crate::coords::read_coordinates(&text) {
        Err(e) if crate::coords::is_file_read_error(&e) => not_found(e.to_string(), Some("READ")),
        Err(e) => refuse(e.to_string()),
        Ok(c) => match c.points.len() {
            0 => not_found("no points".into(), None),
            1 => refuse("1 point; AVL 3.52 hangs on it".into()),
            _ => Ok(Ok(c)),
        },
    }
}

/// The error `e` in the header of a file that starts with `mark` (T3213):
/// AVL reads nothing of UTF-16, and takes a comment or a blank line after
/// UTF-8's mark for the title.
fn marked(e: LexError, mark: Option<crate::text::Mark>, src: &str) -> LexError {
    use crate::text::Mark;
    let message = match mark {
        Some(mark @ Mark::Utf16) => mark.message(),
        Some(Mark::Utf8) => {
            let first = crate::lexer::records(src).next().unwrap_or_default();
            let rest = first.trim_start_matches(['\u{feff}', '\u{ef}', '\u{bb}', '\u{bf}']);
            if !(rest.starts_with(['!', '#']) || rest.trim().is_empty()) {
                return e;
            }
            format!(
                "{}; the file starts with a UTF-8 byte order mark, so AVL takes line 1 for the \
                 title: save it without one",
                e.message
            )
        }
        None => return e,
    };
    LexError { message, ..e }
}

fn parse(
    src: &str,
    mut read: Option<ReadFile<'_>>,
    mut on_close: Option<SurfaceCheck<'_>>,
    mut on_shape: Option<ShapeCheck<'_>>,
    latin1: bool,
    printed: &mut Printed,
) -> Result<AvlFile, LexError> {
    let mut lines = Lines::new_in(src, latin1);
    let mut warnings = Vec::new();
    if !latin1 {
        printed.split = crate::lexer::split_line_warnings(src);
    }
    if let Some(title) = lines.peek() {
        printed.title(&title);
    }
    let mark = crate::text::mark(src);
    let mut header = header(&mut lines, latin1, &mut warnings).map_err(|e| marked(e, mark, src))?;
    if let Some(mark) = mark {
        warnings.push(Warning::new(1, mark.message()));
    }
    let mut surfaces: Vec<Surface> = Vec::new();
    let mut bodies: Vec<Body> = Vec::new();
    // The line of each body's `Nbody Bspace`, for the node-limit warning.
    let mut body_lines: Vec<usize> = Vec::new();
    let mut dropped_bodies: Vec<DroppedBody> = Vec::new();
    let mut active = Active::None;

    while let Some(line) = lines.peek() {
        lines.advance();
        let mut misplaced = |warnings: &mut Vec<Warning>, what: &str| {
            printed.at_line("** Misplaced line", &line);
            // AVL's sentence is VOLAR's with a capital.
            printed.put(&format!(" ** N{}\n", what.trim_start_matches('n')));
            warnings.push(Warning {
                line: line.number,
                message: format!("misplaced line '{}': {what}", line.text),
            });
        };
        match line.keyword().as_str() {
            "EOF " => {
                close_surface(&mut surfaces, active, None, &mut on_close)?;
                check_body_duplicate(&bodies, active, line.number)?;
                close_body(&bodies, active, line.number, &mut warnings)?;
                printed.close(&surfaces, &bodies, active);
                active = Active::None;
                break;
            }
            "CORE" => {
                let v = lines.next_or("VRCOREC VRCOREW SRCORE")?;
                let r = v.getflt(3)?;
                if r.len() < 3 {
                    return Err(missing(&v, 3, r.len()));
                }
                header.core = Some(VortexCore {
                    chord_factor: r[0],
                    width_factor: r[1],
                    source_factor: r[2],
                });
            }
            "SURF" => {
                close_surface(&mut surfaces, active, Some(line.number), &mut on_close)?;
                close_body(&bodies, active, line.number, &mut warnings)?;
                printed.close(&surfaces, &bodies, active);
                let name_line = lines.next_or("the surface name")?;
                printed.building(true, &name_line);
                let name = fortran_name(
                    &name_line,
                    NAME_LENGTH,
                    latin1,
                    "the surface name",
                    &mut warnings,
                );
                let p = lines.next_or("Nchordwise Cspace [Nspanwise Sspace]")?;
                let r = p.getflt(4)?;
                if r.len() < 2 {
                    return Err(missing(&p, 2, r.len()));
                }
                let span = (r.len() >= 4).then(|| SpanSpacing {
                    n_span: fortran_count(r[2]),
                    s_space: r[3],
                });
                let mut surface = Surface::new(name, fortran_count(r[0]), r[1], span);
                surface.line = p.number;
                surfaces.push(surface);
                active = Active::Surface(surfaces.len() - 1);
            }
            "BODY" => {
                close_surface(&mut surfaces, active, Some(line.number), &mut on_close)?;
                check_body_duplicate(&bodies, active, line.number)?;
                close_body(&bodies, active, line.number, &mut warnings)?;
                printed.close(&surfaces, &bodies, active);
                let name_line = lines.next_or("the body name")?;
                printed.building(false, &name_line);
                let name = fortran_name(
                    &name_line,
                    NAME_LENGTH,
                    latin1,
                    "the body name",
                    &mut warnings,
                );
                let l = lines.next_or("Nbody Bspace")?;
                let p = l.read(&[Item::Integer, Item::Real])?;
                let (n, bspace) = (p[0] as i32, p[1]);
                bodies.push(Body {
                    line: l.number,
                    ..Body::new(name, n, bspace)
                });
                body_lines.push(l.number);
                active = Active::Body(bodies.len() - 1);
            }
            "YDUP" => {
                let Some(place) = placement(&mut surfaces, &mut bodies, active) else {
                    misplaced(&mut warnings, "no active surface or body to duplicate");
                    continue;
                };
                let v = lines.next_or("the YDUPLICATE y-location")?;
                let y = v.read(&[Item::Real])?[0];
                if header.iysym != 0 && y == 0.0 {
                    return Err(LexError {
                        line: v.number,
                        column: v.column,
                        message: "YDUPLICATE 0.0 repeats the y-symmetry already set by iYsym; \
                                  use one or the other"
                            .into(),
                    });
                }
                *place.y_duplicate = Some(y);
            }
            "INDE" | "COMP" => {
                let Active::Surface(i) = active else {
                    misplaced(&mut warnings, "no active surface for component index");
                    continue;
                };
                let v = lines.next_or("the component index")?;
                surfaces[i].component = Some(v.read(&[Item::Integer])?[0] as i32);
            }
            k @ ("SCAL" | "TRAN") => {
                let Some(place) = placement(&mut surfaces, &mut bodies, active) else {
                    misplaced(
                        &mut warnings,
                        if k == "SCAL" {
                            "no active surface or body for scaling"
                        } else {
                            "no active surface or body for translation"
                        },
                    );
                    continue;
                };
                let v = lines.next_or("x y z values")?.read(&[Item::Real; 3])?;
                let xyz = [v[0], v[1], v[2]];
                if k == "SCAL" {
                    *place.scale = xyz;
                } else {
                    *place.translate = xyz;
                }
            }
            "ANGL" | "AINC" => {
                let Some(place) = placement(&mut surfaces, &mut bodies, active) else {
                    misplaced(&mut warnings, "no active surface or body for added incid.");
                    continue;
                };
                *place.angle_deg = lines.next_or("the incidence angle")?.read(&[Item::Real])?[0];
            }
            "BSEC" => {
                let Active::Body(i) = active else {
                    misplaced(&mut warnings, "no active body for this section");
                    continue;
                };
                let v = lines.next_or("Xc Yc Zc Rady [Radz]")?;
                let r = v.getflt(5)?;
                if r.len() < 4 {
                    return Err(missing(&v, 4, r.len()));
                }
                bodies[i].sections.push(BodySection {
                    center: [r[0], r[1], r[2]],
                    rad_y: r[3],
                    rad_z: r.get(4).copied().unwrap_or(r[3]),
                });
            }
            "BFIL" => {
                let Active::Body(i) = active else {
                    misplaced(&mut warnings, "no active body for this shape");
                    continue;
                };
                let x_range = airfoil_range(&line);
                let l = lines.next_or("a body file name")?;
                match file_name(l.text) {
                    Some(path) => {
                        printed.note_split(&l);
                        printed.put(&format!("     Reading body shape from file: {path}\n"));
                        let file = BodyFile {
                            path,
                            x_range,
                            line: l.number,
                        };
                        let shape = read
                            .as_mut()
                            .map(|r| super::bodies::check_body_file(&bodies[i], &file, r));
                        let dropped = match shape {
                            Some(Ok(c)) => {
                                printed.points = c.points.len();
                                warnings.extend(too_many_points("body", &file.path, &c, file.line));
                                warnings.extend(hidden_point("body", &file.path, &c, file.line));
                                if let Some(check) = on_shape.as_mut() {
                                    let found = check(&ShapePoints {
                                        kind: ShapeKind::Body,
                                        line: file.line,
                                        points: &c.points,
                                        x_range,
                                    })?;
                                    printed.quoted(&found);
                                    warnings.extend(found);
                                }
                                None
                            }
                            Some(Err(w)) => Some(w),
                            None => None,
                        };
                        bodies[i].files.push(file);
                        if let Some(u) = dropped {
                            let path = &bodies[i].files[bodies[i].files.len() - 1].path;
                            printed.readbl(&u, path);
                            if u.readbl.is_some() && printed.points > 2 && printed.differs.is_none()
                            {
                                printed.differs = Some(Warning {
                                    line: u.warning.line,
                                    message: format!(
                                        "AVL 3.52 keeps body \"{}\", with the {} points it read \
                                         last, where VOLAR drops it",
                                        bodies[i].name, printed.points
                                    ),
                                });
                            }
                            printed.put(&format!(
                                " ** Error reading body from {path}\n    Body not defined\n"
                            ));
                            printed.active = None;
                            warnings.push(u.warning);
                            if let Some(b) = bodies.pop() {
                                dropped_bodies.push(DroppedBody {
                                    name: b.name,
                                    line: b.line,
                                });
                            }
                            body_lines.pop();
                            active = Active::None;
                        }
                    }
                    None => {
                        printed.at_line("** Bad quotes in file name ", &l);
                        warnings.push(Warning {
                            line: l.number,
                            message: format!("bad quotes in file name: {}", l.text),
                        });
                    }
                }
            }
            k @ ("NOWA" | "NOAL" | "NOLO") => {
                let Active::Surface(i) = active else {
                    misplaced(
                        &mut warnings,
                        match k {
                            "NOWA" => "no active surface for wake-shedding flag",
                            "NOAL" => "no active surface for freestream-angles flag",
                            _ => "no active surface for load-disable flag",
                        },
                    );
                    continue;
                };
                let s = &mut surfaces[i];
                match k {
                    "NOWA" => s.wake = false,
                    "NOAL" => s.albe = false,
                    _ => s.load = false,
                }
            }
            "SECT" => {
                let Active::Surface(i) = active else {
                    misplaced(&mut warnings, "no active surface for this section");
                    continue;
                };
                let v = lines.next_or("Xle Yle Zle Chord Ainc [Nspan Sspace]")?;
                let r = v.getflt(7)?;
                if r.len() < 5 {
                    return Err(missing(&v, 5, r.len()));
                }
                surfaces[i].sections.push(Section {
                    line: v.number,
                    xle: [r[0], r[1], r[2]],
                    chord: r[3],
                    ainc_deg: r[4],
                    span: (r.len() >= 7).then(|| SpanSpacing {
                        n_span: fortran_count(r[5]),
                        s_space: r[6],
                    }),
                    airfoil: None,
                    claf: None,
                    cdcl: None,
                    controls: Vec::new(),
                    designs: Vec::new(),
                });
            }
            "CONT" => {
                let Some(sec) = active_section(&mut surfaces, active) else {
                    misplaced(&mut warnings, "no active section for this control");
                    continue;
                };
                let v = lines.next_or("name gain Xhinge XYZhvec SgnDup")?;
                let (name, name_bytes, r) =
                    name_and_numbers(&v, 6, latin1, "the control name", &mut warnings)?;
                sec.controls.push(Control {
                    name,
                    name_bytes,
                    gain: r.first().copied().unwrap_or(1.0),
                    x_hinge: r.get(1).copied().unwrap_or(0.0),
                    hinge_axis: if r.len() >= 5 {
                        [r[2], r[3], r[4]]
                    } else {
                        [0.0; 3]
                    },
                    sgn_dup: r.get(5).copied().unwrap_or(1.0),
                });
            }
            "DESI" => {
                let Some(sec) = active_section(&mut surfaces, active) else {
                    misplaced(&mut warnings, "no active section for this design var.");
                    continue;
                };
                let v = lines.next_or("name weight")?;
                let (name, name_bytes, r) =
                    name_and_numbers(&v, 1, latin1, "the design variable name", &mut warnings)?;
                sec.designs.push(Design {
                    name,
                    name_bytes,
                    weight: r.first().copied().unwrap_or(1.0),
                });
            }
            "CLAF" => {
                let Some(sec) = active_section(&mut surfaces, active) else {
                    misplaced(&mut warnings, "no active section for dCL/da factor");
                    continue;
                };
                let v = lines.next_or("the CLAF factor")?;
                let c = v.read(&[Item::Real])?[0];
                if c <= 0.0 || c >= 2.0 {
                    printed.put(
                        " ** dCL/da factor must be in the range 0..2 -- Setting factor to 1.0\n",
                    );
                    warnings.push(Warning {
                        line: v.number,
                        message: format!("CLAF {c} is outside 0..2; AVL uses 1.0"),
                    });
                }
                sec.claf = Some(c);
            }
            "CDCL" => {
                if let Active::Body(i) = active {
                    // AVL: inside a body with BSEC lines, CDCL is accepted but does
                    // nothing (its data line is then read as a keyword).
                    if bodies[i].sections.is_empty() {
                        misplaced(&mut warnings, "no active surface or section for this polar");
                    }
                    continue;
                }
                let Active::Surface(i) = active else {
                    misplaced(&mut warnings, "no active surface or section for this polar");
                    continue;
                };
                let r = lines
                    .next_or("CL1 CD1 CL2 CD2 CL3 CD3")?
                    .read(&[Item::Real; 6])?;
                let polar = CdCl {
                    points: [[r[0], r[1]], [r[2], r[3]], [r[4], r[5]]],
                };
                let surf = &mut surfaces[i];
                if surf.sections.is_empty() {
                    printed.put(" ** Polar data for surface (all sections)\n");
                }
                // AVL warns when the section before has CDmin <= 0 (its own
                // polar, or the surface's, or none: zero).
                // (AVL 3.52 ainput.f, INPUT: 'previous section defined with no polar'.)
                if let [.., prev, _] = surf.sections.as_slice() {
                    let before = prev.cdcl.or(surf.cdcl);
                    if before.is_none_or(|c| c.as_printed()[1][1] <= 0.0) {
                        printed.put(" * AINPUT: previous section defined with no polar\n");
                    }
                    if before.is_none_or(|c| c.ordered()[1][1] <= 0.0) {
                        warnings.push(Warning {
                            line: line.number,
                            message: "previous section defined with no polar".into(),
                        });
                    }
                }
                if polar.is_unordered() {
                    warnings.push(Warning {
                        line: line.number,
                        message: "the polar's CL values can't be ordered (none is above or \
                                  below the first: equal or NaN); AVL 3.52 then reads past its \
                                  arrays for the middle point, VOLAR keeps the points as written"
                            .into(),
                    });
                }
                match surf.sections.last_mut() {
                    Some(sec) => {
                        printed.polar("section", &polar);
                        sec.cdcl = Some(polar);
                    }
                    None => {
                        printed.polar("surface", &polar);
                        surf.cdcl = Some(polar);
                    }
                }
            }
            k @ ("NACA" | "AIRF" | "AFIL") => {
                let x_range = airfoil_range(&line);
                // AVL clears LRANGE as soon as it has read the keyword line.
                if let Active::Surface(i) = active
                    && !surfaces[i].sections.is_empty()
                    && !range_is_full(x_range)
                {
                    surfaces[i].full_range = false;
                }
                let Some(sec) = active_section(&mut surfaces, active) else {
                    misplaced(&mut warnings, "no active section for this airfoil");
                    continue;
                };
                let shape = match k {
                    "NACA" => Airfoil::Naca(
                        lines.next_or("a NACA number")?.read(&[Item::Integer])?[0] as i32,
                    ),
                    "AIRF" => {
                        // Coordinate pairs until a line that isn't one; that line is
                        // then read as the next keyword.
                        let points = airfoil_points(lines.rest())?;
                        printed.points = points.len();
                        for _ in &points {
                            lines.advance();
                        }
                        if points.len() < 2 {
                            // AVL hangs (or, at the end of the file, quits)
                            // in GETCAM with fewer than two points.
                            return Err(LexError {
                                line: line.number,
                                column: line.column,
                                message: format!(
                                    "AIRFOIL has {} point{}; AVL 3.52 needs at least 2 \
                                     (it hangs or quits on fewer)",
                                    points.len(),
                                    if points.len() == 1 { "" } else { "s" }
                                ),
                            });
                        }
                        if points.len() >= crate::coords::AVL_MAX_POINTS {
                            warnings.push(Warning {
                                line: line.number,
                                // AVL's loop index I is one past the last point.
                                message: format!(
                                    "AIRFOIL has {} points; AVL 3.52 stops on {} or more \
                                     (\"*** AINPUT: Airfoil array overflow.  Increase IBX \
                                     to{:>12}\"), VOLAR reads them all",
                                    points.len(),
                                    crate::coords::AVL_MAX_POINTS,
                                    points.len() + 1
                                ),
                            });
                        }
                        if let Some(check) = on_shape.as_mut() {
                            let found = check(&ShapePoints {
                                kind: ShapeKind::Airfoil,
                                line: line.number,
                                points: &points,
                                x_range,
                            })?;
                            printed.quoted(&found);
                            warnings.extend(found);
                        }
                        Airfoil::Coordinates(points)
                    }
                    _ => {
                        let l = lines.next_or("an airfoil file name")?;
                        match file_name(l.text) {
                            Some(name) => {
                                printed.note_split(&l);
                                printed.put(&format!("     Reading airfoil from file: {name}\n"));
                                if let Some(r) = read.as_mut() {
                                    match check_airfoil_file(&name, l.number, *r)? {
                                        Ok(c) => {
                                            printed.points = c.points.len();
                                            warnings.extend(too_many_points(
                                                "airfoil", &name, &c, l.number,
                                            ));
                                            warnings.extend(hidden_point(
                                                "airfoil", &name, &c, l.number,
                                            ));
                                            if let Some(check) = on_shape.as_mut() {
                                                let found = check(&ShapePoints {
                                                    kind: ShapeKind::Airfoil,
                                                    line: l.number,
                                                    points: &c.points,
                                                    x_range,
                                                })?;
                                                printed.quoted(&found);
                                                warnings.extend(found);
                                            }
                                        }
                                        Err(u) => {
                                            // AVL falls back to its zero-camber airfoil.
                                            printed.readbl(&u, &name);
                                            printed.put(&format!(
                                                " **   Airfoil file not found  : {name}\n \
                                                 **   Using default zero-camber airfoil\n"
                                            ));
                                            warnings.push(u.warning);
                                            sec.airfoil = None;
                                            continue;
                                        }
                                    }
                                }
                                Airfoil::File(name)
                            }
                            None => {
                                printed.at_line("** Bad quotes in file name ", &l);
                                warnings.push(Warning {
                                    line: l.number,
                                    message: format!("bad quotes in file name: {}", l.text),
                                });
                                continue;
                            }
                        }
                    }
                };
                sec.airfoil = Some(AirfoilSpec { shape, x_range });
            }
            _ => {
                printed.note_split(&line);
                printed.put(&format!(
                    "  * Line{:>5} ignored: {}\n",
                    line.number,
                    nline(&line)
                ));
                warnings.push(Warning {
                    line: line.number,
                    message: format!("line ignored: {}", line.text),
                });
            }
        }
    }
    printed.close(&surfaces, &bodies, active);
    close_surface(&mut surfaces, active, None, &mut on_close)?;
    check_body_duplicate(&bodies, active, lines.last_line)?;
    close_body(&bodies, active, lines.last_line, &mut warnings)?;
    // Lines cut inside a UTF-8 character at AVL's 256 bytes (Latin-1 text
    // has one byte per character and is never split).
    if !latin1 {
        for w in std::mem::take(&mut printed.split) {
            crate::warning::insert_in_line_order(&mut warnings, w);
        }
    }
    for sf in &surfaces {
        let limits = surface_limit_warnings(sf, sf.line);
        for w in limits.into_iter().chain(misplaced_strip_warning(sf)) {
            crate::warning::insert_in_line_order(&mut warnings, w);
        }
    }
    for (b, &line) in bodies.iter().zip(&body_lines) {
        if let Some(w) = body_node_limit_warning(b.n_body, line) {
            crate::warning::insert_in_line_order(&mut warnings, w);
        }
    }

    Ok(AvlFile {
        header,
        surfaces,
        bodies,
        warnings,
        dropped_bodies,
    })
}

/// The last section of the active surface, if there is one.
fn active_section(surfaces: &mut [Surface], active: Active) -> Option<&mut Section> {
    match active {
        Active::Surface(i) => surfaces[i].sections.last_mut(),
        Active::Body(_) | Active::None => None,
    }
}

/// Optional `X1 X2` range after an airfoil keyword. Like AVL, a range that can't be
/// read is silently treated as "no range".
// Ported from AVL 3.52 ainput.f: INPUT (IB = INDEX(LINE,' ') ... GETFLT)
fn airfoil_range(line: &Line<'_>) -> Option<[f64; 2]> {
    let n = line.text.len();
    let ib = line.text.find(' ')? + 1; // AVL's 1-based position of the first blank
    if ib + 2 >= n {
        return None;
    }
    let rest = Line {
        number: line.number,
        text: &line.text[ib - 1..],
        full: &line.text[ib - 1..],
        column: line.column_at(ib),
    };
    match rest.getflt(2) {
        Ok(v) if v.len() == 2 => Some([v[0], v[1]]),
        _ => None,
    }
}

/// Most source-line nodes AVL gives one body (`KLMAX` in `MAKEBODY`).
pub const BODY_NODE_LIMIT: i32 = 101;

/// AVL's `MAKEBODY` overflow message for a body that asks for `n_body`
/// nodes, as AVL prints it (list-directed: the number in 12 columns).
pub fn makebody_overflow_message(n_body: i32) -> String {
    format!("* MAKEBODY: Array overflow.  Increase KLMAX to{n_body:>12}")
}

/// The warning for a body whose `Nbody` (on file line `line`) is over
/// [`BODY_NODE_LIMIT`]. AVL prints its overflow message when it builds the
/// body and uses the limit; VOLAR does the same.
// Ported from AVL 3.52 amake.f: MAKEBODY (IF(NVB.GT.KLMAX) ... NVB = KLMAX)
fn body_node_limit_warning(n_body: i32, line: usize) -> Option<Warning> {
    (n_body > BODY_NODE_LIMIT).then(|| {
        Warning::new(
            line,
            format!(
                "Nbody {n_body} is over AVL's limit of {BODY_NODE_LIMIT} nodes; \
                 AVL 3.52 prints \"{}\" and, like VOLAR, uses {BODY_NODE_LIMIT}",
                makebody_overflow_message(n_body)
            ),
        )
    })
}

/// Most chordwise vortices AVL gives one surface (`KCMAX` in `MAKESURF`).
pub const CHORD_VORTEX_LIMIT: i32 = 50;

/// Most spanwise vortices AVL gives one surface from its `Nspanwise`
/// (`KSMAX` in `MAKESURF`).
pub const SPAN_VORTEX_LIMIT: i32 = 500;

/// AVL's `MAKESURF` overflow message for `n` over the array `limit`
/// (`"KCMAX"` or `"KSMAX"`), as AVL prints it.
pub fn makesurf_overflow_message(limit: &str, n: i32) -> String {
    format!("* MAKESURF: Array overflow.  Increase {limit} to{n:>12}")
}

/// The warnings for a surface (its `Nchordwise Cspace [Nspanwise Sspace]`
/// on file line `line`) over AVL's limits: `Nchordwise` over
/// [`CHORD_VORTEX_LIMIT`], then `Nspanwise` over [`SPAN_VORTEX_LIMIT`]. AVL
/// prints each message when it builds the surface (once, not again for a
/// `YDUPLICATE` image) and uses the limit.
// Ported from AVL 3.52 amake.f: MAKESURF (IF(NVC.GT.KCMAX), IF(NVS.GT.KSMAX))
fn surface_limit_warnings(surface: &Surface, line: usize) -> Vec<Warning> {
    let over = |what: &str, n: i32, limit: i32, name: &str| {
        (n > limit).then(|| {
            Warning::new(
                line,
                format!(
                    "{what} {n} is over AVL's limit of {limit}; AVL 3.52 prints \"{}\" \
                     and uses {limit}",
                    makesurf_overflow_message(name, n)
                ),
            )
        })
    };
    let span = surface.span.as_ref().map_or(0, |s| s.n_span);
    over("Nchordwise", surface.n_chord, CHORD_VORTEX_LIMIT, "KCMAX")
        .into_iter()
        .chain(over("Nspanwise", span, SPAN_VORTEX_LIMIT, "KSMAX"))
        .collect()
}

/// Length of AVL's configuration title (`TITLE`, `CHARACTER*80`).
pub const TITLE_LENGTH: usize = 80;

/// Length of AVL's surface and body names (`STITLE`, `BTITLE`, `CHARACTER*40`).
pub const NAME_LENGTH: usize = 40;

/// Last column of a `CONTROL` or `DESIGN` line that AVL reads numbers from
/// (`GETFLT(LINE(NNAME+1:120), ...)`).
pub const NUMBERS_END: usize = 120;

/// Length of AVL's control and design variable names (`DNAME`, `GNAME`,
/// `CHARACTER*16`).
pub const VARIABLE_NAME_LENGTH: usize = 16;

/// The number of bytes AVL reads for `text`: one per character of a file
/// read as Latin-1 (`latin1`), the UTF-8 bytes otherwise.
pub fn avl_bytes(text: &str, latin1: bool) -> usize {
    if latin1 {
        text.chars().count()
    } else {
        text.len()
    }
}

/// `text` stored in a blank-padded Fortran `CHARACTER*len` variable, as AVL
/// stores a title or name: only the first `len` bytes are kept (AVL counts
/// bytes, see [`avl_bytes`]), and trailing blanks don't show. Warns (naming
/// `what`) when text is lost.
///
/// When the cut falls inside a UTF-8 character, AVL keeps that character's
/// first bytes, which are not text; VOLAR drops the character whole and says
/// so in the warning.
// Ported from AVL 3.52 ainput.f: INPUT (TITLE = LINE(1:NLINE), STITLE(NSURF) = LINE(1:NLINE), ...)
fn keep_fortran(
    text: &str,
    len: usize,
    latin1: bool,
    what: &str,
    line: usize,
    warnings: &mut Vec<Warning>,
) -> String {
    let mut used = 0;
    let mut cut = text.len();
    let mut split = None;
    for (b, c) in text.char_indices() {
        let w = if latin1 { 1 } else { c.len_utf8() };
        if used + w > len {
            cut = b;
            if used < len {
                split = Some((c, len - used, w));
            }
            break;
        }
        used += w;
    }
    let kept = text[..cut].trim_end_matches(' ');
    if !text[cut..].trim_matches(' ').is_empty() {
        let message = match split {
            None => format!("{what} is longer than {len} bytes; AVL keeps only '{kept}'"),
            Some((c, k, w)) => format!(
                "{what} is longer than {len} bytes; AVL cuts it inside '{c}' (keeping {k} of \
                 its {w} UTF-8 bytes, which are not text); VOLAR drops that character and keeps \
                 '{kept}'"
            ),
        };
        warnings.push(Warning { line, message });
    }
    kept.to_string()
}

/// A title or name line: AVL's `LINE(1:NLINE)` stored in a `CHARACTER*len`
/// variable ([`keep_fortran`]).
fn fortran_name(
    line: &Line<'_>,
    len: usize,
    latin1: bool,
    what: &str,
    warnings: &mut Vec<Warning>,
) -> String {
    keep_fortran(line.text, len, latin1, what, line.number, warnings)
}

/// The file name AVL takes from the line after an `AFILE` or `BFILE`
/// keyword, given that line's text `LINE(1:NLINE)` (see
/// [`significant_lines`](crate::lexer::significant_lines)):
///
/// - with a double quote on the line, the text between the first quote and
///   the next one (anything before or after the quotes is ignored);
/// - without one, the whole text;
///
/// then `STRIP`ped of leading and trailing blanks (tabs are kept). The name
/// may be empty (`"  "`). `None` when AVL reports "Bad quotes in file name"
/// and skips the keyword: an unclosed quote or an empty pair `""`.
///
/// AVL's `CNAME` holds 256 characters, as many as `LINE`, so it never cuts
/// the name.
///
/// When the keyword is the last line of the file, AVL takes the name `EOF`
/// (`RDLINE`'s end-of-file marker), finds no such file and goes on; VOLAR
/// reports the missing file name as an error instead.
// Ported from AVL 3.52 ainput.f: INPUT (AFIL and BFIL file name lines)
pub fn file_name(text: &str) -> Option<String> {
    let name = match text.find('"') {
        Some(q1) => {
            let rest = &text[q1 + 1..];
            // IDQ2 = INDEX(LINE(IDQ1+1:NLINE),'"') must be > 1.
            match rest.find('"') {
                Some(q2) if q2 > 0 => &rest[..q2],
                _ => return None,
            }
        }
        None => text,
    };
    Some(name.trim_matches(' ').to_string())
}

/// A `CONTROL`/`DESIGN` line: the name up to the first blank, then up to `max` numbers.
// Ported from AVL 3.52 ainput.f: INPUT (NNAME = INDEX(LINE,' ') - 1; GETFLT)
/// The name is stored in a `CHARACTER*16` variable ([`VARIABLE_NAME_LENGTH`]);
/// the numbers are read from columns `NNAME+1` to 120 of the line only.
/// Also returns the name's bytes as AVL reads them, before the cut (see
/// [`Control::name_bytes`]).
fn name_and_numbers(
    line: &Line<'_>,
    max: usize,
    latin1: bool,
    what: &str,
    warnings: &mut Vec<Warning>,
) -> Result<(String, Vec<u8>, Vec<f64>), LexError> {
    let end = line.text.find(' ').unwrap_or(line.text.len());
    // AVL reads the numbers from LINE(NNAME+1:120) only, counting bytes. A
    // character the cut splits is kept whole: before any '!' (which ends
    // `text`) it is in a number field, so AVL's GETFLT fails on its first
    // bytes and VOLAR's on the whole character.
    let (cut, split) = crate::lexer::avl_cut(line.text, NUMBERS_END, latin1);
    let stop = split.map_or(cut, |(c, _, _)| cut + c.len_utf8()).max(end);
    let rest = Line {
        number: line.number,
        text: &line.text[end..stop],
        full: &line.text[end..stop],
        column: line.column_at(end + 1),
    };
    let numbers = rest.getflt(max)?;
    let token = &line.text[..end];
    let bytes = if latin1 {
        // Latin-1 text holds only U+0000 to U+00FF, one byte each.
        token
            .chars()
            .map(|c| u8::try_from(u32::from(c)).unwrap_or(b'?'))
            .collect()
    } else {
        token.as_bytes().to_vec()
    };
    let name = keep_fortran(
        token,
        VARIABLE_NAME_LENGTH,
        latin1,
        what,
        line.number,
        warnings,
    );
    Ok((name, bytes, numbers))
}

fn missing(line: &Line<'_>, need: usize, got: usize) -> LexError {
    LexError {
        line: line.number,
        column: line.column,
        message: format!("expected at least {need} numbers, found {got}"),
    }
}

/// Parse only the header of an `.avl` file.
/// Warnings about the header (a title longer than AVL keeps) are dropped;
/// [`parse_avl`] reports them.
pub fn parse_header(src: &str) -> Result<Header, LexError> {
    header(&mut Lines::new(src), false, &mut Vec::new())
}

#[cfg(test)]
mod tests {
    /// Two sections, so a surface is complete (AVL needs at least 2).
    const SECS: &str = "SECTION\n0 0 0 1 0\nSECTION\n0 1 0 1 0\n";
    use super::*;

    const VANILLA_HEAD: &str = "Plane Vanilla\n#Mach\n 0.0\n#IYsym IZsym Zsym\n 0 0 0.0\n\
        #Sref Cref Bref\n 9.0 0.9 10.0\n#Xref Yref Zref\n0.50 0.0 0.0\n#\nSURFACE\nWing\n";

    #[test]
    fn parses_header_without_cdp() {
        let h = parse_header(VANILLA_HEAD).unwrap();
        assert_eq!(h.title, "Plane Vanilla");
        assert_eq!(h.mach, 0.0);
        assert_eq!((h.iysym, h.izsym, h.zsym), (0, 0, 0.0));
        assert_eq!((h.sref, h.cref, h.bref), (9.0, 0.9, 10.0));
        assert_eq!(h.xyz_ref, [0.5, 0.0, 0.0]);
        assert_eq!(h.cdp, None);
    }

    #[test]
    fn leaves_first_keyword_unread() {
        let mut lines = Lines::new(VANILLA_HEAD);
        header(&mut lines, false, &mut Vec::new()).unwrap();
        assert_eq!(lines.peek().unwrap().text, "SURFACE");
    }

    #[test]
    fn parses_optional_cdp_and_comments() {
        let src =
            "Test ! name\n0.3 ! Mach\n1 -1 -0.5 | iYsym\n12, 1, 15\n0.1 0 0.2\n0.020 | CDp\nSURF\n";
        let h = parse_header(src).unwrap();
        assert_eq!(h.title, "Test");
        assert_eq!(h.mach, 0.3);
        assert_eq!((h.iysym, h.izsym, h.zsym), (1, -1, -0.5));
        assert_eq!(h.cdp, Some(0.02));
    }

    #[test]
    fn rejects_fractional_symmetry_flag() {
        let src = "T\n0\n1.0 0 0\n1 1 1\n0 0 0\n";
        let e = parse_header(src).unwrap_err();
        assert_eq!(e.line, 3);
        assert!(e.message.contains("whole number"), "{e}");
    }

    /// T151: the header is read with AVL's list-directed READ rules.
    #[test]
    fn header_reads_like_avl() {
        let h = |body: &str| parse_header(&format!("T\n{body}"));
        let ok = h("0.3 ! Mach\n1, -1, -0.5\n3*1.5\n1 2*0.25\n0.02 extra text\nSURFACE\n").unwrap();
        assert_eq!(ok.mach, 0.3);
        assert_eq!((ok.iysym, ok.izsym, ok.zsym), (1, -1, -0.5));
        assert_eq!((ok.sref, ok.cref, ok.bref), (1.5, 1.5, 1.5));
        assert_eq!(ok.xyz_ref, [1.0, 0.25, 0.25]);
        assert_eq!(ok.cdp, Some(0.02));
        let no_cdp = h("0\n0 0 0\n1 1 1\n0 0 0\nSURFACE\n").unwrap();
        assert_eq!(no_cdp.cdp, None);
        // "+1 -0 2" is valid for the integer flags.
        let signs = h("0\n+1 -0 2\n1 1 1\n0 0 0\n").unwrap();
        assert_eq!((signs.iysym, signs.izsym, signs.zsym), (1, 0, 2.0));
    }

    #[test]
    fn header_exact_errors() {
        let e = |body: &str| {
            let e = parse_header(&format!("T\n{body}")).unwrap_err();
            (e.line, e.column, e.message)
        };
        let base = "1 1 1\n0 0 0\n";
        assert_eq!(
            e(&format!("0.x\n0 0 0\n{base}")),
            (2, 1, "expected a number, found '0.x'".to_string())
        );
        assert_eq!(
            e(&format!("0\n1.0 0 0\n{base}")),
            (3, 1, "expected a whole number, found '1.0'".to_string())
        );
        assert_eq!(
            e(&format!("0\n2147483648 0 0\n{base}")),
            (
                3,
                1,
                "expected a whole number, found '2147483648'".to_string()
            )
        );
        assert_eq!(
            e(&format!("0\n1 2*0\n{base}")),
            (3, 3, "expected a number, found '2*0'".to_string())
        );
        assert_eq!(
            e("0\n0 0 0\n1 1\n0 0 0\n"),
            (4, 4, "expected 3 numbers, the line ends first".to_string())
        );
        let empty = "empty field: AVL would keep a value from an earlier line here".to_string();
        assert_eq!(e("0\n0 0 0\n1 1 /\n0 0 0\n"), (4, 5, empty.clone()));
        assert_eq!(e("0\n0 0 0\n1,,1\n0 0 0\n"), (4, 3, empty.clone()));
        // An empty CDp value is an error too (AVL would keep an old value).
        assert_eq!(e("0\n0 0 0\n1 1 1\n0 0 0\n,\n"), (6, 1, empty.clone()));
        assert_eq!(e("0\n0 0 0\n1 1 1\n0 0 0\n  /\n"), (6, 3, empty));
    }

    #[test]
    fn reports_missing_reference_values() {
        let src = "T\n0\n0 0 0\n1 1\n0 0 0\n";
        let e = parse_header(src).unwrap_err();
        assert_eq!(e.line, 4);
    }

    #[test]
    fn reports_end_of_file() {
        let e = parse_header("T\n0\n").unwrap_err();
        assert!(e.message.contains("iYsym"), "{e}");
    }

    fn sample(name: &str) -> String {
        std::fs::read_to_string(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../reference/avl-3.52/runs")
                .join(name),
        )
        .unwrap()
    }

    const SURF: &str = "T\n0\n0 0 0\n1 1 1\n0 0 0\n\
        SURFACE\nWing\n8 1.0 12 -1.1\nCOMPONENT\n2\nYDUPLICATE\n0.0\n\
        SCALE\n1 1 2\nTRANSLATE\n0.5 0 0.1\nANGLE\n2.0\nNOWAKE\nNOALBE\nNOLOAD\n\
        SECTION\n0 0 0 1 0\nSECTION\n0 1 0 1 0\n\
        SURFACE\nTail\n4, 1.0\nAINC\n-1\nINDEX\n7\nSECTION\n0 0 0 1 0\nSECTION\n0 1 0 1 0\n";

    #[test]
    fn parses_surface_keywords() {
        let f = parse_avl(SURF).unwrap();
        assert_eq!(f.surfaces.len(), 2);
        let w = &f.surfaces[0];
        assert_eq!(w.name, "Wing");
        assert_eq!((w.n_chord, w.c_space), (8, 1.0));
        assert_eq!(
            w.span,
            Some(SpanSpacing {
                n_span: 12,
                s_space: -1.1
            })
        );
        assert_eq!(w.component, Some(2));
        assert_eq!(w.y_duplicate, Some(0.0));
        assert_eq!(w.scale, [1.0, 1.0, 2.0]);
        assert_eq!(w.translate, [0.5, 0.0, 0.1]);
        assert_eq!(w.angle_deg, 2.0);
        assert!(!w.wake && !w.albe && !w.load);
        let t = &f.surfaces[1];
        assert_eq!(t.span, None);
        assert_eq!(t.angle_deg, -1.0);
        assert_eq!(t.component, Some(7));
        assert!(t.wake && t.albe && t.load);
        assert!(f.warnings.is_empty(), "{:?}", f.warnings);
    }

    #[test]
    fn keywords_match_on_four_letters_any_case() {
        let src = "T\n0\n0 0 0\n1 1 1\n0 0 0\nsurf\nW\n4 1\nNowakeplease\nScal\n2 2 2\nSECTION\n0 0 0 1 0\nSECTION\n0 1 0 1 0\n";
        let f = parse_avl(src).unwrap();
        assert!(!f.surfaces[0].wake);
        assert_eq!(f.surfaces[0].scale, [2.0; 3]);
    }

    #[test]
    fn misplaced_and_unknown_lines_are_warnings() {
        let src = "T\n0\n0 0 0\n1 1 1\n0 0 0\nNOWAKE\nBLAH\nSURFACE\nW\n4 1\nSECTION\n0 0 0 1 0\nSECTION\n0 1 0 1 0\n";
        let f = parse_avl(src).unwrap();
        assert_eq!(f.warnings.len(), 2);
        assert_eq!(f.warnings[0].line, 6);
        assert!(f.warnings[0].message.contains("misplaced"));
        assert!(f.warnings[1].message.contains("ignored"));
    }

    #[test]
    fn eof_keyword_stops_reading() {
        let src = "T\n0\n0 0 0\n1 1 1\n0 0 0\nSURFACE\nA\n4 1\nSECTION\n0 0 0 1 0\nSECTION\n0 1 0 1 0\nEOF\nSURFACE\nB\n4 1\n";
        assert_eq!(parse_avl(src).unwrap().surfaces.len(), 1);
    }

    #[test]
    fn surface_needs_two_numbers() {
        let src = "T\n0\n0 0 0\n1 1 1\n0 0 0\nSURFACE\nA\n4\n";
        let e = parse_avl(src).unwrap_err();
        assert_eq!(e.line, 8);
    }

    #[test]
    fn yduplicate_zero_conflicts_with_iysym() {
        let src = "T\n0\n1 0 0\n1 1 1\n0 0 0\nSURFACE\nA\n4 1\nYDUP\n0.0\n";
        let e = parse_avl(src).unwrap_err();
        assert_eq!(e.line, 10);
        assert!(parse_avl(&format!("{}{SECS}", src.replace("YDUP\n0.0", "YDUP\n1.0"))).is_ok());
    }

    #[test]
    fn reads_core_keyword() {
        let src = "T\n0\n0 0 0\n1 1 1\n0 0 0\nCORE\n0.1 2.5 1.5\n";
        let core = parse_avl(src).unwrap().header.core.unwrap();
        assert_eq!(core.width_factor, 2.5);
    }

    #[test]
    fn parses_vanilla_surfaces() {
        let f = parse_avl(&sample("vanilla.avl")).unwrap();
        let names: Vec<_> = f.surfaces.iter().map(|s| s.name.as_str()).collect();
        assert_eq!(names, ["Wing", "H-stab", "V-stab"]);
        assert_eq!(f.surfaces[0].y_duplicate, Some(0.0));
    }

    #[test]
    fn parses_sections() {
        let src = "T\n0\n0 0 0\n1 1 1\n0 0 0\nSURFACE\nW\n4 1\n\
            SECTION\n0 0 0 1.0 2.0\nSECTION\n0.1, 5, 0.2, 0.8, -1, 10, 1.0\n\
            SECTION\n0 6 0 0.5 0 7\n";
        let f = parse_avl(src).unwrap();
        let s = &f.surfaces[0].sections;
        assert_eq!(s.len(), 3);
        assert_eq!(s[0].xle, [0.0; 3]);
        assert_eq!((s[0].chord, s[0].ainc_deg), (1.0, 2.0));
        assert_eq!(s[0].span, None);
        assert_eq!(
            s[1].span,
            Some(SpanSpacing {
                n_span: 10,
                s_space: 1.0
            })
        );
        // Six numbers: AVL only reads Nspan/Sspace when both are there.
        assert_eq!(s[2].span, None);
        assert!(f.warnings.is_empty(), "{:?}", f.warnings);
    }

    #[test]
    fn section_needs_five_numbers() {
        let src = "T\n0\n0 0 0\n1 1 1\n0 0 0\nSURFACE\nW\n4 1\nSECTION\n0 0 0 1\n";
        assert_eq!(parse_avl(src).unwrap_err().line, 10);
    }

    #[test]
    fn section_without_surface_is_misplaced() {
        let src = "T\n0\n0 0 0\n1 1 1\n0 0 0\nSECTION\n0 0 0 1 0\n";
        let f = parse_avl(src).unwrap();
        assert!(f.warnings[0].message.contains("misplaced"));
    }

    #[test]
    fn parses_vanilla_sections() {
        let f = parse_avl(&sample("vanilla.avl")).unwrap();
        let counts: Vec<_> = f.surfaces.iter().map(|s| s.sections.len()).collect();
        assert_eq!(counts, [2, 2, 2]);
        let tip = &f.surfaces[0].sections[1];
        assert_eq!(tip.xle[1], 5.0);
    }

    const AIRF: &str = "T\n0\n0 0 0\n1 1 1\n0 0 0\nSURFACE\nW\n4 1\n\
        SECTION\n0 0 0 1 0\nNACA\n0012\n\
        SECTION\n0 1 0 1 0\nAIRFOIL 0.1 0.9\n1.0 0.0\n0.5 0.05\n0.0 0.0\n0.5 -0.05\n1.0 0.0\n\
        SECTION\n0 2 0 1 0\nAFILE\nsd7037.dat\n\
        SECTION\n0 3 0 1 0\nAFILE 0 0.8\n\"my foil.dat\" ! comment\nNACA\n2412\n";

    #[test]
    fn parses_airfoils() {
        let f = parse_avl(AIRF).unwrap();
        let s = &f.surfaces[0].sections;
        assert_eq!(s[0].airfoil.as_ref().unwrap().shape, Airfoil::Naca(12));
        let a1 = s[1].airfoil.as_ref().unwrap();
        assert_eq!(a1.x_range, Some([0.1, 0.9]));
        match &a1.shape {
            Airfoil::Coordinates(p) => {
                assert_eq!(p.len(), 5);
                assert_eq!(p[1], [0.5, 0.05]);
            }
            other => panic!("{other:?}"),
        }
        assert_eq!(
            s[2].airfoil.as_ref().unwrap().shape,
            Airfoil::File("sd7037.dat".into())
        );
        // The later NACA replaces the AFILE, as in AVL; the range stays with its keyword.
        let a3 = s[3].airfoil.as_ref().unwrap();
        assert_eq!(a3.shape, Airfoil::Naca(2412));
        assert_eq!(a3.x_range, None);
        assert!(f.warnings.is_empty(), "{:?}", f.warnings);
    }

    #[test]
    fn inline_airfoil_ends_at_next_keyword() {
        // The SECTION after the coordinates must still be read.
        let f = parse_avl(AIRF).unwrap();
        assert_eq!(f.surfaces[0].sections.len(), 4);
    }

    #[test]
    fn quoted_file_names() {
        let f = |t| file_name(t);
        assert_eq!(f("\"my foil.dat\""), Some("my foil.dat".into()));
        assert_eq!(f("  plain.dat "), Some("plain.dat".into()));
        assert_eq!(f("my  foil.dat"), Some("my  foil.dat".into()));
        assert_eq!(f("\"\""), None);
        assert_eq!(f("\"open.dat"), None);
        assert_eq!(f("\""), None);
        assert_eq!(f("\"\"\""), None);
        // Text around the quotes is ignored; the first pair counts.
        assert_eq!(f("pre\"fix.dat\"post"), Some("fix.dat".into()));
        assert_eq!(f("\"one\" \"two\""), Some("one".into()));
        assert_eq!(f("\"a\"\"b\""), Some("a".into()));
        // STRIP removes blanks, not tabs, inside the quotes too.
        assert_eq!(f("\" my foil.dat \""), Some("my foil.dat".into()));
        assert_eq!(f("\"   \""), Some(String::new()));
        assert_eq!(f("\"\t\""), Some("\t".into()));
        assert_eq!(f("\tfoil.dat\t"), Some("\tfoil.dat\t".into()));
        // Single quotes are ordinary characters.
        assert_eq!(f("'a b.dat'"), Some("'a b.dat'".into()));
    }

    #[test]
    fn airfoil_range_rules() {
        let l = |t| Line {
            number: 1,
            text: t,
            full: t,
            column: 1,
        };
        assert_eq!(airfoil_range(&l("AFILE")), None);
        assert_eq!(airfoil_range(&l("AFILE 0.1 0.9")), Some([0.1, 0.9]));
        assert_eq!(airfoil_range(&l("AFILE 0.1")), None);
        assert_eq!(airfoil_range(&l("AFILE x y")), None);
        // AVL ignores a range when the blank is within the last two characters.
        assert_eq!(airfoil_range(&l("NACA 1")), None);
    }

    #[test]
    fn airfoil_before_any_section_is_misplaced() {
        let src = "T\n0\n0 0 0\n1 1 1\n0 0 0\nSURFACE\nW\n4 1\nNACA\n0012\nSECTION\n0 0 0 1 0\nSECTION\n0 1 0 1 0\n";
        let f = parse_avl(src).unwrap();
        assert!(f.warnings[0].message.contains("misplaced"));
    }

    #[test]
    fn parses_b737_airfoil_files() {
        let f = parse_avl(&sample("b737.avl")).unwrap();
        let files: Vec<_> = f
            .surfaces
            .iter()
            .flat_map(|s| &s.sections)
            .filter_map(|s| match &s.airfoil.as_ref()?.shape {
                Airfoil::File(n) => Some(n.as_str()),
                _ => None,
            })
            .collect();
        assert_eq!(files.len(), 7);
        assert!(files.iter().all(|f| *f == "a1.dat"), "{files:?}");
    }

    #[test]
    fn parses_claf_and_cdcl() {
        let src = "T\n0\n0 0 0\n1 1 1\n0 0 0\nSURFACE\nW\n4 1\n\
            CDCL\n-0.5 0.02 0.4 0.01 1.2 0.03\n\
            SECTION\n0 0 0 1 0\nCLAF\n1.1\n\
            SECTION\n0 1 0 1 0\nCDCL\n0 0.01 1 0.012 -1 0.02\nCLAF\n2.5\n";
        let f = parse_avl(src).unwrap();
        let surf = &f.surfaces[0];
        assert_eq!(surf.cdcl.unwrap().points[1], [0.4, 0.01]);
        let s = &surf.sections;
        assert_eq!(s[0].claf, Some(1.1));
        assert_eq!(s[0].cdcl, None);
        assert_eq!(s[0].cdcl_used(surf), surf.cdcl.as_ref());
        assert_eq!(s[1].cdcl.unwrap().points[2], [-1.0, 0.02]);
        assert_eq!(s[1].cdcl_used(surf), s[1].cdcl.as_ref());
        assert_eq!(s[1].claf_used(), 1.0);
        assert_eq!(f.warnings.len(), 1);
        assert!(f.warnings[0].message.contains("CLAF"));
    }

    /// T152: keyword value lines are read with AVL's list-directed READ rules.
    #[test]
    fn keyword_values_read_like_avl() {
        const HEAD: &str = "T\n0\n0 0 0\n1 1 1\n0 0 0\n";
        let surf = format!(
            "{HEAD}SURFACE\nW\n4 1\nCOMPONENT\n+3\nYDUPLICATE\n2*0.5\nSCALE\n1,2,3 ! s\n\
             TRANSLATE\n3*0.25\nANGLE\n-2.5d0\nCDCL\n-0.5 0.02 2*0.01 1.2 0.03\n\
             SECTION\n0 0 0 1 0\nNACA\n0012\nCLAF\n1.1\nSECTION\n0 1 0 1 0\n"
        );
        let f = parse_avl(&surf).unwrap();
        let w = &f.surfaces[0];
        assert_eq!(w.component, Some(3));
        assert_eq!(w.y_duplicate, Some(0.5));
        assert_eq!(w.scale, [1.0, 2.0, 3.0]);
        assert_eq!(w.translate, [0.25, 0.25, 0.25]);
        assert_eq!(w.angle_deg, -2.5);
        let polar = w.cdcl.as_ref().unwrap();
        assert_eq!(polar.points, [[-0.5, 0.02], [0.01, 0.01], [1.2, 0.03]]);
        assert_eq!(
            w.sections[0].airfoil.as_ref().unwrap().shape,
            Airfoil::Naca(12)
        );
        assert_eq!(w.sections[0].claf, Some(1.1));
        let body = parse_avl(&format!("{HEAD}BODY\nFuse\n10, 1.0\n")).unwrap();
        assert_eq!((body.bodies[0].n_body, body.bodies[0].b_space), (10, 1.0));
    }

    #[test]
    fn keyword_values_exact_errors() {
        const HEAD: &str = "T\n0\n0 0 0\n1 1 1\n0 0 0\n";
        let surf = format!("{HEAD}SURFACE\nW\n4 1\n");
        let sec = format!("{surf}SECTION\n0 0 0 1 0\n");
        let e = |src: String| {
            let e = parse_avl(&src).unwrap_err();
            (e.line, e.column, e.message)
        };
        let num = |t: &str| format!("expected a number, found '{t}'");
        let whole = |t: &str| format!("expected a whole number, found '{t}'");
        let short = |n: usize| format!("expected {n} numbers, the line ends first");
        let empty = "empty field: AVL would keep a value from an earlier line here".to_string();
        assert_eq!(e(format!("{HEAD}BODY\nF\n10.0 1\n")), (8, 1, whole("10.0")));
        assert_eq!(e(format!("{HEAD}BODY\nF\n10\n")), (8, 3, short(2)));
        assert_eq!(e(format!("{surf}YDUPLICATE\ny0\n")), (10, 1, num("y0")));
        assert_eq!(e(format!("{surf}COMPONENT\n1.5\n")), (10, 1, whole("1.5")));
        assert_eq!(e(format!("{surf}SCALE\n1 1\n")), (10, 4, short(3)));
        assert_eq!(
            e(format!("{surf}TRANSLATE\n1 / 2\n")),
            (10, 3, empty.clone())
        );
        assert_eq!(e(format!("{surf}ANGLE\n,\n")), (10, 1, empty.clone()));
        assert_eq!(
            e(format!("{surf}CDCL\n0 0.01 1 0.02 x 0.03\n")),
            (10, 15, num("x"))
        );
        assert_eq!(e(format!("{sec}NACA\n2412.0\n")), (12, 1, whole("2412.0")));
        assert_eq!(e(format!("{sec}CLAF\n1.1.1\n")), (12, 1, num("1.1.1")));
        assert_eq!(e(format!("{sec}CLAF\n2*\n")), (12, 1, empty));
    }

    #[test]
    fn cdcl_needs_six_numbers() {
        let src = "T\n0\n0 0 0\n1 1 1\n0 0 0\nSURFACE\nW\n4 1\nCDCL\n0 0.01 1 0.02\n";
        assert_eq!(parse_avl(src).unwrap_err().line, 10);
    }

    #[test]
    fn parses_cdcl_samples() {
        let f = parse_avl(&sample("testcdcl_surface.avl")).unwrap();
        assert!(f.surfaces.iter().any(|s| s.cdcl.is_some()));
        let f = parse_avl(&sample("testcdcl-section.avl")).unwrap();
        assert!(
            f.surfaces
                .iter()
                .flat_map(|s| &s.sections)
                .any(|s| s.cdcl.is_some())
        );
    }

    const CTRL: &str = "T\n0\n0 0 0\n1 1 1\n0 0 0\nSURFACE\nW\n4 1\n\
        SECTION\n0 0 0 1 0\nCONTROL\nflap 1.0 0.75 0. 0. 0. 1.\n\
        CONTROL\naileron -1.0 0.75 0 0 0 -1 ! sign flips on the mirror\n\
        DESIGN\ntwist 0.5\n\
        SECTION\n0 1 0 1 0\nCONTROL\nflap\nCONTROL\nelevator 2 0.6\n\
        CONTROL\nslat 1 -0.2 0 1 0\nDESIGN\ntw\nDESIGN\ntaper\n";

    #[test]
    fn parses_controls_and_designs() {
        let f = parse_avl(CTRL).unwrap();
        let s = &f.surfaces[0].sections;
        assert_eq!(
            s[0].controls[0],
            Control {
                name: "flap".into(),
                name_bytes: b"flap".to_vec(),
                gain: 1.0,
                x_hinge: 0.75,
                hinge_axis: [0.0; 3],
                sgn_dup: 1.0
            }
        );
        assert_eq!(s[0].controls[1].sgn_dup, -1.0);
        assert_eq!(s[0].controls[1].gain, -1.0);
        assert_eq!(s[0].designs[0].weight, 0.5);
        assert!(f.warnings.is_empty(), "{:?}", f.warnings);
    }

    #[test]
    fn control_defaults_follow_avl() {
        let f = parse_avl(CTRL).unwrap();
        let c = &f.surfaces[0].sections[1].controls;
        // Name only: gain 1, hinge 0, no axis, duplicate sign +1.
        assert_eq!((c[0].gain, c[0].x_hinge, c[0].sgn_dup), (1.0, 0.0, 1.0));
        assert_eq!((c[1].gain, c[1].x_hinge), (2.0, 0.6));
        // Five numbers: the axis is read, the duplicate sign defaults to +1.
        assert_eq!(c[2].hinge_axis, [0.0, 1.0, 0.0]);
        assert_eq!(c[2].sgn_dup, 1.0);
        assert_eq!(f.surfaces[0].sections[1].designs[1].weight, 1.0);
    }

    #[test]
    fn variable_names_follow_avl_numbering() {
        let f = parse_avl(CTRL).unwrap();
        assert_eq!(f.control_names(), ["flap", "aileron", "elevator", "slat"]);
        // AVL treats "tw" as a prefix of "twist" and merges them.
        assert_eq!(f.design_names(), ["twist", "taper"]);
    }

    #[test]
    fn bad_control_numbers_are_an_error() {
        let src = "T\n0\n0 0 0\n1 1 1\n0 0 0\nSURFACE\nW\n4 1\nSECTION\n0 0 0 1 0\n\
            CONTROL\nflap 1.0 x\n";
        assert_eq!(parse_avl(src).unwrap_err().line, 12);
    }

    #[test]
    fn parses_b737_controls() {
        let f = parse_avl(&sample("b737.avl")).unwrap();
        assert_eq!(
            f.control_names(),
            ["slat", "flap", "aileron", "elevator", "rudder"]
        );
    }

    const BODY: &str = "T\n0\n0 0 0\n1 1 1\n0 0 0\n\
        BODY\nFuse pod\n12 1.0\nTRANSLATE\n-1 0 0.1\nSCALE\n1 1 2\nBFILE\nfuseBD.dat\n\
        SURFACE\nWing\n4 1\nSECTION\n0 0 0 1 0\nSECTION\n0 1 0 1 0\n\
        BODY\nNacelle\n8, -1.0\nYDUPLICATE\n0\nTRANSLATE\n0 2 0\nBFILE 0 0.9\n\"my body.dat\"\n\
        BSEC\n0 0 0 0.5\nBSEC\n1 0 0 0.4 0.3\nANGLE\n3\n";

    #[test]
    fn parses_bodies() {
        let f = parse_avl(BODY).unwrap();
        assert_eq!(f.bodies.len(), 2);
        let b = &f.bodies[0];
        assert_eq!(b.name, "Fuse pod");
        assert_eq!((b.n_body, b.b_space), (12, 1.0));
        assert_eq!(b.translate, [-1.0, 0.0, 0.1]);
        assert_eq!(b.scale, [1.0, 1.0, 2.0]);
        assert_eq!(b.file().unwrap().path, "fuseBD.dat");
        let n = &f.bodies[1];
        assert_eq!(n.y_duplicate, Some(0.0));
        assert_eq!(n.translate[1], 2.0);
        let file = n.file().unwrap();
        assert_eq!(file.path, "my body.dat");
        assert_eq!(file.x_range, Some([0.0, 0.9]));
        assert_eq!(n.sections.len(), 2);
        assert_eq!(n.sections[0].rad_z, 0.5);
        assert_eq!(n.sections[1].rad_z, 0.3);
        assert_eq!(n.angle_deg, 3.0);
        // The surface between the bodies keeps its own keywords.
        assert_eq!(f.surfaces[0].sections.len(), 2);
        assert_eq!(f.surfaces[0].translate, [0.0; 3]);
        assert!(f.warnings.is_empty(), "{:?}", f.warnings);
    }

    #[test]
    fn body_count_must_be_whole() {
        let src = "T\n0\n0 0 0\n1 1 1\n0 0 0\nBODY\nB\n12.0 1.0\n";
        assert_eq!(parse_avl(src).unwrap_err().line, 8);
    }

    #[test]
    fn surface_keywords_in_a_body_are_misplaced() {
        let src = "T\n0\n0 0 0\n1 1 1\n0 0 0\nBODY\nB\n12 1.0\nNOWAKE\nSECTION\n0 0 0 1 0\n";
        let f = parse_avl(src).unwrap();
        assert!(f.warnings[0].message.contains("misplaced"));
        assert!(f.warnings[1].message.contains("misplaced"));
    }

    #[test]
    fn body_on_symmetry_plane_cannot_be_duplicated() {
        let src = "T\n0\n0 0 0\n1 1 1\n0 0 0\nBODY\nB\n12 1.0\nYDUP\n0\n";
        assert!(parse_avl(src).is_err());
        let next = format!("{src}BODY\nC\n10 1\n");
        assert!(parse_avl(&next).is_err());
        // Closed by a SURFACE instead: AVL does not check (kept as in AVL).
        let surf = format!("{src}SURFACE\nW\n4 1\n{SECS}");
        assert!(parse_avl(&surf).is_ok());
    }

    #[test]
    fn parses_body_samples() {
        let f = parse_avl(&sample("bd.avl")).unwrap();
        assert_eq!(f.bodies.len(), 1);
        assert_eq!(f.bodies[0].file().unwrap().path, "fuseBD.dat");
        let f = parse_avl(&sample("supra.avl")).unwrap();
        assert!(!f.bodies.is_empty());
    }

    #[test]
    fn parses_vanilla_sample_header() {
        let h = parse_header(&sample("vanilla.avl")).unwrap();
        assert_eq!(h.title, "Plane Vanilla");
        assert_eq!((h.sref, h.cref, h.bref), (9.0, 0.9, 10.0));
    }

    #[test]
    fn parses_b737_sample_header() {
        let h = parse_header(&sample("b737.avl")).unwrap();
        assert_eq!(h.title, "Boeing 737-800");
        assert_eq!(h.mach, 0.78);
        assert_eq!((h.sref, h.cref, h.bref), (1260.0, 11.0, 113.0));
        assert_eq!(h.xyz_ref, [60.0, 0.0, 0.0]);
        assert_eq!(h.cdp, None);
    }

    /// T166: the title keeps 80 characters, surface and body names 40,
    /// control and design names 16, as AVL's CHARACTER variables do.
    #[test]
    fn names_keep_avl_lengths_with_a_warning_when_cut() {
        let name =
            |n: usize| -> String { (0..n).map(|i| (b'a' + (i % 26) as u8) as char).collect() };
        for (title_len, surf_len, body_len, var_len) in [
            (79, 39, 39, 15),
            (80, 40, 40, 16),
            (81, 41, 41, 17),
            (120, 60, 45, 30),
        ] {
            let src = format!(
                "{}\n0\n0 0 0\n1 1 1\n0 0 0\nSURFACE\n{}\n8 1.0 12 1.0\nSECTION\n0 0 0 1 0\n\
                 CONTROL\n{} 1 0.5 0 1 0 1\nDESIGN\n{} 1\nSECTION\n0 1 0 1 0\nBODY\n{}\n10 1.0\n",
                name(title_len),
                name(surf_len),
                name(var_len),
                name(var_len),
                name(body_len),
            );
            let f = parse_avl(&src).unwrap();
            assert_eq!(f.header.title, name(title_len.min(80)));
            assert_eq!(f.surfaces[0].name, name(surf_len.min(40)));
            assert_eq!(f.bodies[0].name, name(body_len.min(40)));
            let sec = &f.surfaces[0].sections[0];
            assert_eq!(sec.controls[0].name, name(var_len.min(16)));
            assert_eq!(sec.designs[0].name, name(var_len.min(16)));
            let mut want = Vec::new();
            let mut cut = |line: usize, what: &str, len: usize, n: usize| {
                if n > len {
                    want.push(Warning {
                        line,
                        message: format!(
                            "{what} is longer than {len} bytes; AVL keeps only '{}'",
                            name(len)
                        ),
                    });
                }
            };
            cut(1, "the title", 80, title_len);
            cut(7, "the surface name", 40, surf_len);
            cut(12, "the control name", 16, var_len);
            cut(14, "the design variable name", 16, var_len);
            cut(18, "the body name", 40, body_len);
            assert_eq!(
                f.warnings, want,
                "{title_len} {surf_len} {body_len} {var_len}"
            );
        }
    }

    #[test]
    fn blanks_past_the_length_are_not_text_lost() {
        // 40 characters, then blanks before an inline comment: nothing is lost.
        let wing = "W".repeat(40);
        let src = format!("T\n0\n0 0 0\n1 1 1\n0 0 0\nSURFACE\n{wing}    ! comment\n8 1.0\n{SECS}");
        let f = parse_avl(&src).unwrap();
        assert_eq!(f.surfaces[0].name, wing);
        assert!(f.warnings.is_empty(), "{:?}", f.warnings);
        // A blank inside the kept part stays; trailing blanks of the cut go.
        let src = format!(
            "T\n0\n0 0 0\n1 1 1\n0 0 0\nSURFACE\n{} {}x\n8 1.0\n{SECS}",
            "a".repeat(38),
            " ".repeat(5)
        );
        let f = parse_avl(&src).unwrap();
        assert_eq!(f.surfaces[0].name, "a".repeat(38));
        assert_eq!(f.warnings.len(), 1);
    }

    /// T278: non-ASCII text gets no warning any more (T168's), since lines
    /// and number columns are cut at AVL's bytes.
    #[test]
    fn non_ascii_text_gives_no_warning() {
        let src = "T\n0\n0 0 0\n1 1 1\n0 0 0\nSURFACE\nAile \u{e9}\n8 1.0\nFOO\n# \u{221e}\nSECTION\n0 0 0 1 0\nSECTION\n0 1 0 1 0\n";
        let f = parse_avl(src).unwrap();
        let w: Vec<_> = f
            .warnings
            .iter()
            .map(|w| (w.line, w.message.as_str()))
            .collect();
        assert_eq!(w, [(9, "line ignored: FOO")]);
        assert_eq!(f.surfaces[0].name, "Aile \u{e9}");
    }

    /// T3209: a name cut inside a character keeps the character's first
    /// bytes, and then every name has a character per byte; the names of files
    /// stay text. A file without such a name, or not of UTF-8 text, is left
    /// as it was.
    #[test]
    fn cut_names_keep_the_bytes_avl_keeps() {
        let file = |title: &str, surface: &str, control: &str, design: &str| {
            format!(
                "{title}\n0\n0 0 0\n1 1 1\n0 0 0\nSURFACE\n{surface}\n8 1.0\n\
                 SECTION\n0 0 0 1 0\nAFILE\nfl\u{fc}gel.dat\nCONTROL\n{control} 1 0 0 0 0 1\n\
                 DESIGN\n{design} 1\nSECTION\n0 1 0 1 0\nBODY\nR\u{fc}mpf\n8 1.0\nBFILE\nno.dat\n"
            )
        };
        let bytewise = |t: &str| -> String { t.bytes().map(char::from).collect() };
        let dir = std::path::Path::new("no such folder");
        // `n` bytes, then the letter.
        let at = |n: usize| format!("{}\u{fc}b", "a".repeat(n));
        let whole = ("T\u{fc}", "Fl\u{fc}gel", "Kl\u{f6}ppe", "\u{e4}ndern");
        for (k, (title, surface, control, design)) in [
            (at(79), whole.1.into(), whole.2.into(), whole.3.into()),
            (whole.0.into(), at(39), whole.2.into(), whole.3.into()),
            (whole.0.into(), whole.1.into(), at(15), whole.3.into()),
            (whole.0.into(), whole.1.into(), whole.2.into(), at(15)),
        ]
        .into_iter()
        .enumerate()
        {
            let bytes = file(&title, &surface, &control, &design).into_bytes();
            let mut f = parse_avl_bytes_in_checking(&bytes, dir, |_| Ok(())).unwrap();
            let before = f.clone();
            assert!(keep_cut_names(&mut f, &bytes, dir), "{k}");
            let cut = |t: &str, n: usize| bytewise(t).chars().take(n).collect::<String>();
            assert_eq!(f.header.title, cut(&title, 80), "{k}");
            assert_eq!(f.surfaces[0].name, cut(&surface, 40), "{k}");
            let section = &f.surfaces[0].sections[0];
            assert_eq!(section.controls[0].name, cut(&control, 16), "{k}");
            assert_eq!(section.designs[0].name, cut(&design, 16), "{k}");
            // Nothing else changed: the names back, it is the file read.
            let mut back = before.clone();
            for (to, from) in names_mut(&mut back).into_iter().zip(names_mut(&mut f)) {
                to.clone_from(from);
            }
            assert_eq!(f, back, "{k}");
            assert_eq!(
                f.surfaces[0].sections[0].airfoil,
                before.surfaces[0].sections[0].airfoil
            );
        }
        // A cut between two letters, or none; Latin-1 text; plain text.
        let same = file(&at(78), &at(38), &at(14), whole.3).into_bytes();
        let latin1 = crate::text::latin1_bytes(&file(&at(79), &at(39), &at(15), &at(15))).unwrap();
        let plain = b"T\n0\n0 0 0\n1 1 1\n0 0 0\n".to_vec();
        for bytes in [same, latin1, plain] {
            let mut f = parse_avl_bytes_in_checking(&bytes, dir, |_| Ok(())).unwrap();
            let before = f.clone();
            assert!(!keep_cut_names(&mut f, &bytes, dir));
            assert_eq!(f, before);
        }
    }
}
