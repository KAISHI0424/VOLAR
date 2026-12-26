//! The main menu's `PLOP` (`OPLSET` in plutil.f): AVL's plot options. VOLAR
//! draws its plots in the editor, so the options change nothing here; the
//! menu is kept for sessions that go through it (`volar replay`).

use volar_io::fortran_fmt::fortran_f;
use volar_io::userio::{askc_split, getflt, read_reals};

use crate::options::InputEnded;

/// AVL's plot options, as its main program sets them ([`Default`]).
#[derive(Debug, Clone, PartialEq)]
pub struct PlotOptions {
    /// `IDEV`: a plot window opens (1) or not (0).
    pub graphics: bool,
    /// `IDEVH == 4`: colour PostScript.
    pub color: bool,
    /// `IPSLU < 0`: a PostScript file per plot.
    pub files: bool,
    /// `LSVMOV`: a movie is written to PostScript. No option changes it.
    pub movie: bool,
    /// `PLOTAR`: the aspect ratio of a plot.
    pub aspect: f64,
    /// `SCRNFRAC`: the window's share of the screen, negative for portrait.
    pub screen: f64,
    /// `SIZE`, inches.
    pub size: f64,
    /// `XPAGE` and `YPAGE`, inches.
    pub page: [f64; 2],
    /// `XMARG` and `YMARG`, inches.
    pub margins: [f64; 2],
    /// `CH`: the letters' width over the size.
    pub font: f64,
    /// `LCURS`: blow up with the cursor, not the keyboard. AVL never sets
    /// it, so it starts as the zero its build leaves there.
    pub cursor: bool,
    /// `LCREV`: reverse video (the menu changes it without showing it).
    pub reverse: bool,
}

impl Default for PlotOptions {
    fn default() -> Self {
        Self {
            graphics: true,
            color: true,
            files: false,
            movie: false,
            aspect: 0.75,
            screen: 0.70,
            size: 9.0,
            page: [11.0, 8.5],
            margins: [0.0; 2],
            font: 0.017,
            cursor: false,
            reverse: false,
        }
    }
}

/// The menu's text (format 2000).
// Ported from AVL 3.52 plutil.f: OPLSET (format 2000)
#[must_use]
pub fn plot_listing(o: &PlotOptions) -> String {
    let flag = |b: bool| if b { " T" } else { " F" };
    let f8 = |x: f64| fortran_f(x, 8, 4);
    let f6 = |x: f64| fortran_f(x, 6, 2);
    let way = if o.screen > 0.0 {
        "Landscape "
    } else {
        "Portrait  "
    };
    let input = if o.cursor { "Cursor    " } else { "Keyboard  " };
    format!(
        concat!(
            " ...............................................\n\n",
            "  G raphics-enable flag        {}\n",
            "  C olor PostScript output?    {}\n",
            "  I ndividual PS file output?  {}\n",
            "  H ardcopy movie PS output?   {}\n\n",
            "  A spect ratio of plot object {}\n",
            "  W indow/screen size fraction {}\n\n",
            "  S ize of plot object         {}\"\n",
            "  P age dimensions             {} x{}\"\n",
            "  M argins from page edges     {}\",{}\"\n",
            "  F ont size (relative)        {}\n\n",
            "  O rientation of plot:        {}\n",
            "  B lowup input method:        {}\n",
        ),
        flag(o.graphics),
        flag(o.color),
        flag(o.files),
        flag(o.movie),
        f8(o.aspect),
        f8(o.screen.abs()),
        f6(o.size),
        f6(o.page[0]),
        f6(o.page[1]),
        f6(o.margins[0]),
        f6(o.margins[1]),
        f8(o.font),
        way,
        input,
    )
}

/// `ASKR(prompt, value)`: a blank line keeps the value, a line that is not a
/// number asks again.
// Ported from AVL 3.52 userio.f: ASKR
fn askr<'i>(
    prompt: &str,
    value: &mut f64,
    input: &mut impl Iterator<Item = &'i str>,
    out: &mut String,
) -> Result<(), InputEnded> {
    loop {
        out.push('\n');
        out.push_str(prompt);
        out.push_str("   r>  ");
        let l: String = input.next().ok_or(InputEnded)?.chars().take(80).collect();
        if l.trim_matches(' ').is_empty() {
            return Ok(());
        }
        if let Ok(f) = read_reals(&l, 1) {
            *value = f[0].value.unwrap_or(*value);
            return Ok(());
        }
    }
}

/// `OPLSET`: the menu, then commands until a blank line or `0`. The first
/// letter counts. `G`, `C`, `I` and `B` toggle, `O` swaps the page's
/// dimensions, `R` (not listed) reverses the colours, and `S`, `A`, `P`,
/// `M`, `F`, `W` take their numbers from the line or ask for those it
/// lacks; a line with something that is not a number has none.
///
/// # Errors
/// [`InputEnded`] when the input ends while AVL waits for a line.
// Ported from AVL 3.52 plutil.f: OPLSET
pub fn plot_menu<'i>(
    o: &mut PlotOptions,
    input: &mut impl Iterator<Item = &'i str>,
    out: &mut String,
) -> Result<(), InputEnded> {
    loop {
        out.push_str(&plot_listing(o));
        out.push_str("\n      Option, Value   (or <Return>)    c>  ");
        let (command, arg) = askc_split(input.next().ok_or(InputEnded)?);
        let mut r = [0.0; 64];
        let n = getflt(&arg, &mut r, 0).unwrap_or(0);
        // A pair from the line, the second or both asked where it is short.
        let mut pair = |v: &mut [f64; 2], names: [&str; 2], out: &mut String| {
            let n = n.min(2);
            v[..n].copy_from_slice(&r[..n]);
            (n..2).try_for_each(|k| askr(names[k], &mut v[k], input, out))
        };
        match command.chars().next().unwrap_or(' ').to_ascii_uppercase() {
            '0' | ' ' => return Ok(()),
            'G' => o.graphics = !o.graphics,
            'C' => o.color = !o.color,
            'I' => o.files = !o.files,
            'P' => pair(
                &mut o.page,
                ["Enter page X dimension (in)", "Enter page Y dimension (in)"],
                out,
            )?,
            'M' => pair(
                &mut o.margins,
                ["Enter page X margin (in)", "Enter page Y margin (in)"],
                out,
            )?,
            'S' if n > 0 => o.size = r[0],
            'S' => askr("Enter size (in)", &mut o.size, input, out)?,
            'A' if n > 0 => o.aspect = r[0],
            'A' => askr("Enter aspect ratio", &mut o.aspect, input, out)?,
            'F' if n > 0 => o.font = r[0],
            'F' => askr("Enter character font size", &mut o.font, input, out)?,
            'W' => {
                let mut share = o.screen.abs();
                if n > 0 {
                    share = r[0];
                } else {
                    askr("Enter window/screen size fraction", &mut share, input, out)?;
                }
                // SIGN(ASF, SCRNFR): the orientation stays.
                o.screen = share.abs().copysign(o.screen);
            }
            'B' => o.cursor = !o.cursor,
            'O' => {
                o.screen = -o.screen;
                out.push_str("\n Swapping X,Y page dimensions\n");
                o.page.swap(0, 1);
            }
            'R' => o.reverse = !o.reverse,
            _ => out.push_str(" *** Item not recognized ***\n"),
        }
    }
}
