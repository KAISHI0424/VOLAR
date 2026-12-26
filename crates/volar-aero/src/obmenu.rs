//! OPER's `OB` menu, the off-body flow survey: points typed, on a line, on
//! a grid or from a file, the velocities the last solution has there
//! ([`crate::offbody`]), and their listing.

use std::path::Path;

use volar_geom::Vec3;
use volar_io::fortran_fmt::{fortran_g, fortran_i};
use volar_io::userio::{GetfltError, Item, askc_split, getflt, read_items};

use crate::exec::references;
use crate::offbody::{MAX_POINTS, SurveyState, grid_points, line_points, off_body_listing};
use crate::oper::{OperStop, stripped, write_listing};
use crate::operx::OperSolver;

/// The menu after its count of points (format 1110).
const COMMANDS: &str = "
    I nput off-body xyz points
    L ine of off-body points
    G rid of off-body points
    R ead  off-body xyz points
    W rite off-body xyz points
    S how  off-body points\u{20}
    C lear off-body points\u{20}
    T ranslate off-body points\u{20}
    P lot flow survey velocities
    F low survey output
    X execute flow survey
";

/// The menu's input and output with the values it keeps between answers.
struct Asker<'a, I> {
    lines: &'a mut I,
    out: &'a mut Vec<u8>,
    /// `RINPUT(1..3)`: a null field keeps the value read there before.
    rinput: [f64; 3],
}

impl<'l, I: Iterator<Item = &'l str>> Asker<'_, I> {
    fn say(&mut self, text: &str) {
        self.out.extend_from_slice(text.as_bytes());
    }

    fn line(&mut self) -> Result<&'l str, OperStop> {
        self.lines.next().ok_or(OperStop::InputEnded)
    }

    /// `ASKS`, its prompt without trailing blanks: `None` for a blank answer, of which `width` characters count.
    fn text(&mut self, prompt: &str, width: usize) -> Result<Option<String>, OperStop> {
        self.say(&format!("\n{prompt}   s>  "));
        let answer: String = self.line()?.chars().take(width).collect();
        Ok((!stripped(&answer).is_empty()).then_some(answer))
    }

    /// `GETFLT` of three numbers into `RINPUT`: whether there were three.
    /// Where AVL stops with a runtime error, the session stops.
    fn three(&mut self, text: &str) -> Result<bool, OperStop> {
        match getflt(text, &mut self.rinput, 3) {
            Ok(n) => Ok(n == 3),
            Err(GetfltError::NotANumber { .. }) => Ok(false),
            Err(GetfltError::PastEnd { .. }) => Err(OperStop::Unsupported("OB".into())),
        }
    }

    /// A point of a line or grid into `p`, which stays as it was unless the
    /// answer has three numbers; false for a blank answer.
    fn corner(&mut self, prompt: &str, p: &mut [f64; 3]) -> Result<bool, OperStop> {
        let Some(answer) = self.text(prompt, 80)? else {
            return Ok(false);
        };
        if self.three(&answer)? {
            *p = self.rinput;
        }
        Ok(true)
    }

    /// `ASKI`: a blank or null answer keeps `value`, one that is not a whole
    /// number is asked again.
    fn count(&mut self, prompt: &str, value: &mut i64) -> Result<(), OperStop> {
        loop {
            self.say(&format!("\n{prompt}   i>  "));
            let line: String = self.line()?.chars().take(80).collect();
            if stripped(&line).is_empty() {
                return Ok(());
            }
            if let Ok(f) = read_items(&line, &[Item::Integer]) {
                if let Some(v) = f[0].value {
                    // An integer item reads as an exact i32 value.
                    #[allow(clippy::cast_possible_truncation)]
                    {
                        *value = v as i64;
                    }
                }
                return Ok(());
            }
        }
    }
}

fn vec(p: [f64; 3]) -> Vec3 {
    Vec3::new(p[0], p[1], p[2])
}

/// `S`: the points (nothing without any).
fn show(points: &[Vec3], out: &mut Vec<u8>) {
    if points.is_empty() {
        return;
    }
    out.extend_from_slice(b"  \n   I        X             Y             Z\n");
    for (i, p) in points.iter().enumerate() {
        #[allow(clippy::cast_possible_wrap)]
        let i = fortran_i(i as i64 + 1, 4);
        out.extend_from_slice(format!("{i}   {}\n", three_g(p)).as_bytes());
    }
}

/// `3(G14.6)`.
fn three_g(p: &Vec3) -> String {
    [p.x, p.y, p.z].map(|v| fortran_g(v, 14, 6)).concat()
}

/// `X` and the first half of `P`: the matrices when they are not valid
/// (`OBAIC`) and the velocities of the last solution (`OBVELSUM`), or why
/// not. Whether the velocities are there now.
fn execute(s: &mut OperSolver, out: &mut Vec<u8>) -> Result<bool, OperStop> {
    let (Some((t, _)), Some(setup)) = (&s.last, s.last_setup.clone()) else {
        out.extend_from_slice(b" * Execute flow solution first!\n");
        return Ok(false);
    };
    if s.survey.points.is_empty() {
        out.extend_from_slice(b" * No off-body points!\n");
        return Ok(false);
    }
    let header = &s.case.avl.header;
    if s.survey.matrices.is_none() {
        out.extend_from_slice(
            b"  Building off-body h.v. AIC matrix...\n  Building off-body source+doublet AIC matrix...\n  Building off-body velocity matrix...\n",
        );
        let xyz = s.survey.xyz_ref;
        s.survey.matrices = Some(setup.off_body_matrices(header, &s.mesh, xyz, &s.survey.points));
        s.survey.summed = false;
        s.session.survey_bodies(header, &s.mesh, xyz);
        s.last_setup = s.session.kept_setup();
    }
    if !s.survey.summed {
        out.extend_from_slice(b"  Summing off-body velocities...\n");
        let m = s.survey.matrices.as_ref().expect("just built");
        s.survey.velocities = setup
            .off_body_velocities(&s.mesh, &t.point, &s.deldes, m)
            .map_err(|e| OperStop::Trim(format!("{e:?}")))?;
        s.survey.summed = true;
    }
    Ok(true)
}

/// OPER's `OB` menu until its blank line. `dir` is the folder of the files
/// `R`, `W` and `F` name; without one they are not supported.
///
/// AVL quirks kept: one point on a line, or along a side of a grid, is not
/// a number; `T` without three numbers moves nothing but still asks for a
/// new `X`; `F` prints the velocities of the last `X` here with the angles
/// of now (zero after OPER's `I`); `R` stops after `NOBMAX - NOB + 1` lines,
/// good or not. AVL leaves the counts and corners unset until they are
/// given; VOLAR starts them at 0. Points typed past `NOBMAX` overwrite
/// AVL's other arrays; VOLAR leaves them out with a note.
///
/// # Errors
/// [`OperStop::InputEnded`], [`OperStop::Unsupported`] for `P` where AVL
/// draws its plot, and [`OperStop::WriteFailed`].
// Ported from AVL 3.52 obsetup.f: OBOPER
pub fn survey_menu<'l>(
    s: &mut OperSolver,
    dir: Option<&Path>,
    lines: &mut impl Iterator<Item = &'l str>,
    out: &mut Vec<u8>,
) -> Result<(), OperStop> {
    let mut ask = Asker {
        lines,
        out,
        rinput: [0.0; 3],
    };
    let mut corners = [[0.0; 3]; 4];
    let (mut np, mut ni, mut nj) = (0, 0, 0);
    let unsupported = |c: &str| OperStop::Unsupported(format!("OB {c}"));
    loop {
        let nob = s.survey.points.len();
        ask.say(&format!(
            "\n   ======================================\n    # off-body points: {nob:4} max: {MAX_POINTS:4}\n{COMMANDS}\n ..Select action   c>  "
        ));
        let (com, arg) = askc_split(ask.line()?);
        // The most points a line or grid may add.
        #[allow(clippy::cast_possible_wrap)]
        let room = MAX_POINTS as i64 - nob as i64 - 1;
        match com.as_bytes()[0] {
            b' ' => return Ok(()),
            b'C' => {
                s.survey.points.clear();
                s.survey.reset();
            }
            b'S' => show(&s.survey.points, ask.out),
            b'T' => {
                if nob > 0 {
                    let Some(answer) = ask.text(" Enter dx,dy,dz translation :", 80)? else {
                        show(&s.survey.points, ask.out);
                        continue;
                    };
                    if ask.three(&answer)? {
                        let d = ask.rinput;
                        for p in &mut s.survey.points {
                            *p = Vec3::new(p.x + d[0], p.y + d[1], p.z + d[2]);
                        }
                    }
                }
                s.survey.reset();
            }
            b'I' => {
                while let Some(answer) = ask.text(" Enter x,y,z point :", 80)? {
                    if !ask.three(&answer)? {
                        break;
                    }
                    if s.survey.points.len() == MAX_POINTS {
                        ask.say(&format!(" VOLAR note: at most {MAX_POINTS} points\n"));
                        break;
                    }
                    let [x, y, z] = ask.rinput;
                    s.survey.points.push(Vec3::new(x, y, z));
                    s.survey.reset();
                }
                show(&s.survey.points, ask.out);
            }
            b'L' => {
                if !ask.corner(" Enter first x,y,z point of line:", &mut corners[0])?
                    || !ask.corner(" Enter last x,y,z point of line:", &mut corners[1])?
                {
                    continue;
                }
                ask.count(" Enter # of points on line:", &mut np)?;
                if np > 0 && np <= room {
                    let [a, b] = [corners[0], corners[1]].map(vec);
                    let new = line_points(a, b, usize::try_from(np).expect("positive"));
                    s.survey.points.extend(new);
                    s.survey.reset();
                    show(&s.survey.points, ask.out);
                }
            }
            b'G' => {
                ask.say("  Mesh points - define 4 points around perimeter\n");
                let mut given = true;
                for (p, nth) in corners.iter_mut().zip(["1st", "2nd", "3rd", "4th"]) {
                    let prompt = format!(" Enter x,y,z of {nth} grid corner point:");
                    given = given && ask.corner(&prompt, p)?;
                }
                if !given {
                    continue;
                }
                ask.count(" Enter # of points between pts 1/2 and 3/4:", &mut ni)?;
                ask.count(" Enter # of points between pts 2/3 and 4/1:", &mut nj)?;
                if ni > 0 && nj > 0 && ni * nj <= room {
                    let [ni, nj] = [ni, nj].map(|n| usize::try_from(n).expect("positive"));
                    let new = grid_points(&corners.map(vec), ni, nj);
                    s.survey.points.extend(new);
                    s.survey.reset();
                    show(&s.survey.points, ask.out);
                }
            }
            c @ (b'R' | b'W') => {
                let name = if arg.is_empty() {
                    match ask.text("Enter filename of off-body points", 128)? {
                        Some(name) => name,
                        None => continue,
                    }
                } else {
                    arg
                };
                let name = stripped(&name);
                let path = dir.ok_or_else(|| unsupported(&com))?.join(typed(name));
                let done = if c == b'R' {
                    read_points(s, &mut ask, &path)?
                } else {
                    write_points(&s.survey.points, &path)?
                };
                if !done {
                    ask.say(&format!("\n ** Open error on file: {name}\n"));
                }
            }
            b'F' => {
                if s.survey.matrices.is_none() || !s.survey.summed {
                    ask.say(" * Execute off-body flow survey first!\n");
                    continue;
                }
                let (alpha, beta, _) = s.session.flight_state();
                let text = off_body_listing(
                    &SurveyState {
                        refs: references(&s.case.avl.header),
                        xyz_ref: s.survey.xyz_ref,
                        axes: s.axes,
                        alpha,
                        beta,
                        mach: s.survey.mach,
                    },
                    &s.survey.points,
                    &s.survey.velocities,
                );
                let name = if arg.is_empty() {
                    ask.text("Enter filename, or <return> for screen output", 80)?
                } else {
                    Some(arg)
                };
                match name {
                    None => ask.say(&text),
                    Some(name) => {
                        let path = dir
                            .ok_or_else(|| unsupported(&com))?
                            .join(typed(name.trim_end_matches(' ')));
                        write_listing(&path, text.as_bytes(), "", ask.out, ask.lines)?;
                    }
                }
            }
            b'X' => {
                execute(s, ask.out)?;
            }
            b'P' => {
                if execute(s, ask.out)? {
                    return Err(unsupported(&com));
                }
            }
            _ => ask.say(" Option not recognized\n"),
        }
    }
}

/// `R`: adds the points of the file at `path`, one to a line (a line without
/// three numbers is passed over), and shows them all. False when the file
/// can't be opened.
fn read_points<'l, I: Iterator<Item = &'l str>>(
    s: &mut OperSolver,
    ask: &mut Asker<'_, I>,
    path: &Path,
) -> Result<bool, OperStop> {
    let Ok(bytes) = std::fs::read(path) else {
        return Ok(false);
    };
    let text = volar_io::text::decode(&bytes).text;
    let records = MAX_POINTS + 1 - s.survey.points.len();
    for line in text.lines().take(records) {
        let line: String = line.chars().take(80).collect();
        if ask.three(&line)? && s.survey.points.len() < MAX_POINTS {
            let [x, y, z] = ask.rinput;
            s.survey.points.push(Vec3::new(x, y, z));
        }
    }
    s.survey.reset();
    show(&s.survey.points, ask.out);
    Ok(true)
}

/// The file AVL opens for the typed `name`.
fn typed(name: &str) -> String {
    volar_io::text::typed_file_name(name, volar_io::text::latin1_widths()).into_owned()
}

/// `W`: the points to a new file, one to a line. False when the file is
/// there already or can't be made.
fn write_points(points: &[Vec3], path: &Path) -> Result<bool, OperStop> {
    use std::io::Write;
    let Ok(mut file) = std::fs::File::create_new(path) else {
        return Ok(false);
    };
    let text: String = points
        .iter()
        .map(|p| format!("  {}\n", three_g(p)))
        .collect();
    file.write_all(text.as_bytes())
        .map_err(|e| OperStop::WriteFailed(format!("{}: {e}", path.display())))?;
    Ok(true)
}
