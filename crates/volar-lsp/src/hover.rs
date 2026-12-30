//! Hover help for `.avl` files (T507): what a keyword does and what each
//! number on a data line means, with its unit. The text follows AVL's user
//! guide (`reference/avl-3.52/avl_doc-AVL350-04242025.txt`).

use lsp_types::{Hover, HoverContents, MarkupContent, MarkupKind, Position, Range};

use crate::layout::{Data, Field, LineRole, Role, data_fields, fields, keyword_args, roles};

/// Help for one keyword.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KeywordDoc {
    /// The keyword as AVL's user guide spells it.
    pub name: &'static str,
    /// What it does.
    pub text: &'static str,
    /// The lines it takes, as the user guide writes them (empty if none).
    pub lines: &'static [&'static str],
}

const fn kd(name: &'static str, text: &'static str, lines: &'static [&'static str]) -> KeywordDoc {
    KeywordDoc { name, text, lines }
}

/// The help for a 4-letter key from [`crate::layout::KEYWORDS`].
pub fn keyword_doc(key: &str) -> Option<KeywordDoc> {
    Some(match key {
        "SURF" => kd(
            "SURFACE",
            "Starts a lifting surface, defined until the next SURFACE or BODY keyword or the end of the file.",
            &["surface name", "Nchord  Cspace  [ Nspan  Sspace ]"],
        ),
        "BODY" => kd(
            "BODY",
            "Starts a body, modelled as a source+doublet line along its axis (slender-body theory), defined until the next SURFACE or BODY keyword or the end of the file.",
            &["body name", "Nbody  Bspace"],
        ),
        "SECT" => kd(
            "SECTION",
            "Defines an airfoil-section camber line at a spanwise station of the surface. Chord and incidence are interpolated linearly between sections; a surface needs at least two.",
            &["Xle  Yle  Zle  Chord  Ainc  [ Nspan  Sspace ]"],
        ),
        "YDUP" => kd(
            "YDUPLICATE",
            "Adds a mirror image of this surface or body about the X-Z plane at Y = Ydupl. Only allowed with iYsym = 0.",
            &["Ydupl"],
        ),
        "SCAL" => kd(
            "SCALE",
            "Scales the whole surface or body; applied before TRANSLATE. Chords are scaled by Xscale.",
            &["Xscale  Yscale  Zscale"],
        ),
        "TRAN" => kd(
            "TRANSLATE",
            "Moves the whole surface or body without changing its section or shape coordinates.",
            &["dX  dY  dZ"],
        ),
        "ANGL" => kd(
            "ANGLE",
            "Adds dAinc to the incidence of every section of this surface (same as AINC).",
            &["dAinc"],
        ),
        "AINC" => kd(
            "AINC",
            "Adds dAinc to the incidence of every section of this surface (same as ANGLE).",
            &["dAinc"],
        ),
        "NOWA" => kd(
            "NOWAKE",
            "This surface sheds no wake: its strips get no Kutta condition, so it has near-zero net lift but still a moment.",
            &[],
        ),
        "NOAL" => kd(
            "NOALBE",
            "This surface ignores alpha, beta and the p, q, r rates; it sees only the perturbation velocities (ground plane, tunnel walls, a nearby aircraft).",
            &[],
        ),
        "NOLO" => kd(
            "NOLOAD",
            "This surface's force and moment are left out of the configuration totals (usually used with NOALBE).",
            &[],
        ),
        "COMP" => kd(
            "COMPONENT",
            "Groups surfaces with the same Lcomp into one component; vortices on the same component do not use the finite-core model on each other.",
            &["Lcomp"],
        ),
        "INDE" => kd(
            "INDEX",
            "Old name of COMPONENT: groups surfaces with the same Lcomp into one component.",
            &["Lcomp"],
        ),
        "NACA" => kd(
            "NACA",
            "Sets this section's camber line to a NACA 4-digit shape. Optional X1 X2 on the keyword line take only that x/c range (0.0 1.0 by default).",
            &["NACA 4-digit number"],
        ),
        "AIRF" => kd(
            "AIRFOIL",
            "Gives this section's airfoil as x/c y/c pairs, from the trailing edge round the leading edge and back; the list ends at the first line without two numbers. Optional X1 X2 on the keyword line take only that x/c range.",
            &["x/c(1)  y/c(1)", "x/c(2)  y/c(2)", "..."],
        ),
        "AFIL" => kd(
            "AFILE",
            "Reads this section's airfoil from an XFOIL-type coordinate file (first line is the airfoil's name). Use double quotes around a name with blanks. Optional X1 X2 on the keyword line take only that x/c range.",
            &["filename"],
        ),
        "BFIL" => kd(
            "BFILE",
            "Reads the body's side-view profile from an airfoil-type file; the body is round, with diameter equal to the profile's thickness. Optional X1 X2 on the keyword line take only that x range.",
            &["filename"],
        ),
        "CLAF" => kd(
            "CLAF",
            "Scales this section's lift slope: dcl/da = 2 pi CLaf (done by moving the control points). About 1 + 0.77 t/c for thick airfoils.",
            &["CLaf"],
        ),
        "CDCL" => kd(
            "CDCL",
            "A simple profile-drag polar CD(CL): parabolic between CL1..CL2 and CL2..CL3, rising fast below CL1 and above CL3. On a SURFACE it applies to all its sections.",
            &["CL1 CD1  CL2 CD2  CL3 CD3"],
        ),
        "CONT" => kd(
            "CONTROL",
            "A hinge deflection at this section driven by a control variable. Declare it at every section the control surface spans, ends included.",
            &["name  gain  Xhinge  XYZhvec  SgnDup"],
        ),
        "DESI" => kd(
            "DESIGN",
            "Perturbs this section's Ainc by a design parameter: Ainc_total = Ainc + Wdes * value.",
            &["DName  Wdes"],
        ),
        "CORE" => kd(
            "CORE",
            "Vortex core scaling factors for all horseshoe-vortex trailing legs; the core size is the largest factor times chord or strip width.",
            &["VRCOREC  VRCOREW  SRCORE"],
        ),
        "BSEC" => kd(
            "BSEC",
            "A body cross-section. AVL 3.52 reads it but does not use it.",
            &["Xc  Yc  Zc  Rady  [ Radz ]"],
        ),
        "EOF " => kd(
            "EOF",
            "End of the configuration: AVL stops reading here.",
            &[],
        ),
        _ => return None,
    })
}

/// Markdown for a keyword's hover.
pub fn keyword_markdown(doc: &KeywordDoc) -> String {
    let mut s = format!("**{}**\n\n{}", doc.name, doc.text);
    if !doc.lines.is_empty() {
        s.push_str("\n\n```avl\n");
        s.push_str(doc.name);
        s.push('\n');
        for l in doc.lines {
            s.push_str(l);
            s.push('\n');
        }
        s.push_str("```");
    }
    s
}

/// The line a data kind sits on, for the hover's last line.
fn line_label(data: Data) -> &'static str {
    match data {
        Data::Mach => "header line 2: Mach",
        Data::Symmetry => "header line 3: iYsym iZsym Zsym",
        Data::RefDims => "header line 4: Sref Cref Bref",
        Data::RefPoint => "header line 5: Xref Yref Zref",
        Data::Cdp => "optional header line 6: CDp",
        Data::Core => "CORE line",
        Data::SurfaceSpacing => "SURFACE line",
        Data::BodySpacing => "BODY line",
        Data::Component => "COMPONENT line",
        Data::YDuplicate => "YDUPLICATE line",
        Data::Scale => "SCALE line",
        Data::Translate => "TRANSLATE line",
        Data::Angle => "ANGLE line",
        Data::Cdcl => "CDCL line",
        Data::Section => "SECTION line",
        Data::Naca => "NACA line",
        Data::AirfoilPoint => "AIRFOIL point",
        Data::Claf => "CLAF line",
        Data::Control => "CONTROL line",
        Data::Design => "DESIGN line",
        Data::BodySection => "BSEC line",
        Data::XRange => "optional x/c range on the keyword line",
    }
}

/// Markdown for column `index` of a `data` line, or `None` past the last
/// column AVL reads.
pub fn column_markdown(data: Data, index: usize) -> Option<String> {
    let c = data.columns().get(index)?;
    let unit = if c.unit.is_empty() {
        String::new()
    } else {
        format!(" ({})", c.unit)
    };
    Some(format!(
        "**{}**{} - {}\n\n{}, column {}",
        c.name,
        unit,
        c.meaning,
        line_label(data),
        index + 1
    ))
}

/// What the digits under `NACA` name (T2578): the camber and thickness AVL
/// takes from them and, for a 5-digit number, which AVL takes apart the
/// same way (T2572), the section it really names. `None` for text that is
/// no plain number of digits.
pub(crate) fn naca_text(digits: &str) -> Option<String> {
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let n: i32 = digits.parse().ok()?;
    let (camber, at, thickness) = (n / 1000, n % 1000 / 100, n % 100);
    let read = format!(
        "{camber} % camber at {} % of the chord, {thickness} % thickness",
        10 * at
    );
    if n <= 9999 && camber == 0 {
        return Some(format!(
            "NACA {n:04}: symmetric (no camber), {thickness} % thickness"
        ));
    }
    if n <= 9999 && at > 0 {
        return Some(format!("NACA {n:04}: {read}"));
    }
    let misread = format!("AVL 3.52 and VOLAR read it as {read}");
    let real = volar_geom::naca_airfoil::Naca::parse(&n.to_string());
    Some(if real.is_ok() && n > 9999 {
        // Hundredths: 0.15 per unit of the first digit.
        let lift = 15 * camber.div_euclid(10);
        let reflex = if at == 1 {
            ", reflexed at the rear"
        } else {
            ""
        };
        format!(
            "NACA {n}: design lift coefficient {}.{:02}, highest camber near {} % of the \
             chord{reflex}, {thickness} % thickness\n\nNot a 4-digit section: {misread}. Use the \
             real section's file with AFILE (`volar airfoil {n}` writes it)",
            lift / 100,
            lift % 100,
            5 * (camber % 10),
        )
    } else {
        format!("NACA {n:04} is not a 4-digit section: {misread}")
    })
}

/// The 0-based character column of UTF-16 offset `utf16` in `line`.
pub(crate) fn char_column(line: &str, utf16: u32) -> usize {
    let mut units = 0u32;
    for (i, ch) in line.chars().enumerate() {
        units += ch.len_utf16() as u32;
        if units > utf16 {
            return i;
        }
    }
    line.chars().count()
}

/// The UTF-16 offset of 0-based character column `col` in `line`.
pub(crate) fn utf16_column(line: &str, col: usize) -> u32 {
    line.chars().take(col).map(|c| c.len_utf16() as u32).sum()
}

/// The text of 0-based line `n`, split as LSP splits lines (`\n`, `\r\n`
/// or `\r`).
pub(crate) fn nth_line(text: &str, n: usize) -> Option<&str> {
    let mut rest = text;
    for _ in 0..n {
        let i = rest.find(['\n', '\r'])?;
        let skip = if rest[i..].starts_with("\r\n") { 2 } else { 1 };
        rest = &rest[i + skip..];
    }
    Some(match rest.find(['\n', '\r']) {
        Some(i) => &rest[..i],
        None => rest,
    })
}

fn markdown_hover(value: String, line: u32, raw: &str, f: &Field<'_>) -> Hover {
    Hover {
        contents: HoverContents::Markup(MarkupContent {
            kind: MarkupKind::Markdown,
            value,
        }),
        range: Some(Range::new(
            Position::new(line, utf16_column(raw, f.start)),
            Position::new(line, utf16_column(raw, f.end)),
        )),
    }
}

/// The keyword before line `index` in `roles` (for a name line).
fn owner(roles: &[LineRole<'_>], index: usize) -> Option<&'static str> {
    roles[..index].iter().rev().find_map(|r| match r.role {
        Role::Keyword(k) => Some(k),
        _ => None,
    })
}

/// The hover at `pos` in an `.avl` document, if the position is on a
/// keyword, a number with a known column, the title, a name or a file name.
pub fn avl_hover(text: &str, pos: Position) -> Option<Hover> {
    avl_hover_at(text, None, pos)
}

/// [`avl_hover`] of the `.avl` file at `path` (T2395): on an `AFILE` or
/// `BFILE` file name it also says what the file beside it holds, its first
/// line (the shape's name) and how many coordinate points follow, or why
/// it can't be read.
pub fn avl_hover_at(text: &str, path: Option<&std::path::Path>, pos: Position) -> Option<Hover> {
    let raw = nth_line(text, pos.line as usize)?;
    let col = char_column(raw, pos.character);
    let all = roles(text);
    let index = all
        .iter()
        .position(|r| r.line.number == pos.line as usize + 1)?;
    let lr = &all[index];
    let hit = |f: &Field<'_>| f.start <= col && col < f.end;
    let fs = fields(&lr.line);
    match lr.role {
        Role::Keyword(k) => {
            let first = fs.first()?;
            if hit(first) {
                let doc = keyword_doc(k)?;
                return Some(markdown_hover(keyword_markdown(&doc), pos.line, raw, first));
            }
            if matches!(k, "NACA" | "AIRF" | "AFIL" | "BFIL") {
                let args = data_fields(Data::XRange, keyword_args(&lr.line));
                let i = args.iter().position(hit)?;
                let md = column_markdown(Data::XRange, i)?;
                return Some(markdown_hover(md, pos.line, raw, &args[i]));
            }
            None
        }
        Role::Data(d) => {
            let ds = data_fields(d, fs);
            let i = ds.iter().position(hit)?;
            let mut md = column_markdown(d, i)?;
            // T2578: which section the number is.
            if d == Data::Naca
                && let Some(section) = naca_text(ds[i].text)
                && let Some(end) = md.rfind("\n\n")
            {
                md.insert_str(end, &format!("\n\n{section}"));
            }
            Some(markdown_hover(md, pos.line, raw, &ds[i]))
        }
        Role::Title | Role::Name | Role::FileName => {
            let whole = Field {
                start: fs.first()?.start,
                end: fs.last()?.end,
                text: lr.line.text,
            };
            if !hit(&whole) {
                return None;
            }
            let md = match lr.role {
                Role::Title => "**Title** - the configuration's name".to_string(),
                Role::Name if owner(&all, index) == Some("BODY") => "**Body name**".to_string(),
                Role::Name => "**Surface name**".to_string(),
                _ if owner(&all, index) == Some("BFIL") => {
                    "**Body shape file** - side-view profile, relative to the .avl file's folder"
                        .to_string()
                }
                _ => {
                    "**Airfoil file** - XFOIL-type coordinates, relative to the .avl file's folder"
                        .to_string()
                }
            };
            // T2395: what the named file holds.
            let md = match (lr.role, path) {
                (Role::FileName, Some(p)) => {
                    let name = volar_io::avl::file_name(lr.line.text).unwrap_or_default();
                    let dir = p.parent().unwrap_or(std::path::Path::new(""));
                    let file = dir.join(&name);
                    let words = shape_file_words(&file, &name);
                    if owner(&all, index) == Some("BFIL") {
                        format!("{md}\n\n{words}")
                    } else {
                        // T2583: how thick and how cambered the airfoil is.
                        format!("{md}\n\n{words}{}", airfoil_size(&file))
                    }
                }
                // T1337: the surfaces its wake lag is with.
                (Role::Name, Some(p)) if owner(&all, index) != Some("BODY") => {
                    let before = all[..index].iter();
                    let n = before.filter(|r| r.role == Role::Keyword("SURF")).count();
                    match lag_words(text, p, n.wrapping_sub(1)) {
                        Some(words) => format!("{md}\n\n{words}"),
                        None => md,
                    }
                }
                _ => md,
            };
            Some(markdown_hover(md, pos.line, raw, &whole))
        }
        Role::Other => None,
    }
}

/// T1337: which surfaces the wake lag of `--rate-terms` is with for the
/// file's surface `n` (from 0): the ones ahead of it and behind it whose
/// `COMPONENT` is another (`volar_aero::lag::lag_distances`), and the ones
/// that share its component, which get none. `None` for a file that does
/// not load, or with one surface.
fn lag_words(text: &str, path: &std::path::Path, n: usize) -> Option<String> {
    let dir = path.parent().unwrap_or(std::path::Path::new(""));
    let bytes = crate::diagnostics::load_bytes(text, Some(path));
    let latin1 = volar_io::text::decode(&bytes).latin1;
    let file = volar_geom::input::load_avl_bytes(&bytes, dir).ok()?;
    let mesh = volar_geom::mesh::Mesh::from_avl(&file, dir, latin1).ok()?;
    let sources = volar_geom::strips::avl_surfaces(&file);
    let of = |k: usize| sources.get(k).map(|a| a.surface);
    let own = (0..mesh.surfaces.len()).find(|&k| of(k) == Some(n))?;
    // Other surfaces of the file by name, each once: an image is its surface.
    let names = |ks: &mut dyn Iterator<Item = usize>| -> Vec<String> {
        let mut seen: Vec<usize> = ks.filter_map(of).filter(|&s| s != n).collect();
        seen.sort_unstable();
        seen.dedup();
        let name = |s: &usize| format!("`{}`", file.surfaces[*s].name.trim());
        seen.iter().map(name).collect()
    };
    let component = mesh.surfaces[own].component;
    let alike = |k: &usize| mesh.surfaces[*k].component == component;
    let shared = names(&mut (0..mesh.surfaces.len()).filter(alike));
    let pairs = mesh.lagging_surfaces();
    let ahead = names(&mut pairs.iter().filter(|p| of(p.1) == Some(n)).map(|p| p.0));
    let behind = names(&mut pairs.iter().filter(|p| of(p.0) == Some(n)).map(|p| p.1));
    let list = |v: &[String]| match v {
        [] => String::new(),
        [one] => one.clone(),
        [first @ .., last] => format!("{} and {last}", first.join(", ")),
    };
    let lag = match (ahead.is_empty(), behind.is_empty()) {
        (true, true) if shared.is_empty() => return None,
        (true, true) => "none".to_string(),
        (false, true) => format!("behind {}", list(&ahead)),
        (true, false) => format!("ahead of {}", list(&behind)),
        (false, false) => format!("behind {}, ahead of {}", list(&ahead), list(&behind)),
    };
    let with = if shared.is_empty() {
        String::new()
    } else {
        format!(
            " It shares `COMPONENT` {component} with {}, and surfaces of one component have no lag between them unless `--lag-pairs` names them.",
            list(&shared)
        )
    };
    Some(format!(
        "Wake lag with other surfaces (`--rate-terms`): {lag}.{with}"
    ))
}

/// T2583: " Thickness 9.24 % at 28 % of the chord, camber 3.03 % at 42 % of
/// the chord." for an airfoil file, as `volar check --airfoils` says; T3739:
/// why AVL stops or hangs on one, in the words of the editor's error; empty
/// for one without points.
fn airfoil_size(file: &std::path::Path) -> String {
    let words = match volar_geom::section::file_shape(file, [0.0, 1.0]) {
        None => return String::new(),
        Some(Ok(shape)) => shape.size_words(),
        Some(Err(why)) => why.trim_start_matches("airfoil: ").to_string(),
    };
    let (first, rest) = words.split_at(1);
    format!(" {}{rest}.", first.to_ascii_uppercase())
}

/// T2395: "`NAME`: SD7037-092-88, 61 points." for an airfoil or body file
/// (its first line, then the lines that hold two numbers), or "`NAME`:
/// can't be read (ERROR)." for one that does not read.
pub fn shape_file_words(file: &std::path::Path, name: &str) -> String {
    match std::fs::read(file) {
        Err(e) => format!("`{name}`: can't be read ({e})."),
        Ok(bytes) => {
            let (first, points) = shape_summary(&bytes);
            format!(
                "`{name}`: {first}, {points} point{}.",
                if points == 1 { "" } else { "s" }
            )
        }
    }
}

/// T2401: an airfoil or body file's first line and point count (the
/// lines below it that hold two numbers); `None` when it does not read.
pub fn shape_file_summary(file: &std::path::Path) -> Option<(String, usize)> {
    std::fs::read(file).ok().map(|b| shape_summary(&b))
}

fn shape_summary(bytes: &[u8]) -> (String, usize) {
    let text = crate::diagnostics::file_text(bytes);
    let mut lines = text.lines();
    let first = lines.next().unwrap_or("").trim().to_string();
    let points = lines
        .filter(|l| {
            let mut f = l.split_whitespace();
            matches!(
                (
                    f.next().map(str::parse::<f64>),
                    f.next().map(str::parse::<f64>)
                ),
                (Some(Ok(_)), Some(Ok(_)))
            )
        })
        .count();
    (first, points)
}
