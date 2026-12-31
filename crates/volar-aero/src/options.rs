//! OPER's `O` command (`OPTGET`): the menu of print flags, force options,
//! axis conventions, Z symmetry, the spanwise reference axis and the
//! vortex core sizes, replayed without solving. The values live in
//! [`OperOptions`], which a caller hands on to its solver setup
//! ([`OperOptions::axis_options`], [`crate::exec::clamp_core`] values,
//! `volar_geom::normals::clamp_span_axis`).

use crate::aic::image_planes;
use crate::body_setup::source_core;
use crate::exec::{AxisOptions, CoreItem, clamp_core};
use crate::sfforc::{ForceOptions, NearField};
use volar_geom::normals::clamp_span_axis;
use volar_io::avl::AvlFile;
use volar_io::fortran_fmt::{fortran_f, fortran_i};
use volar_io::userio::{
    InputEnded, Item, RecordsError, askc_split, getflt_fields, read_items_from_records,
};

/// The values `OPTGET` shows and changes.
#[derive(Debug, Clone, PartialEq)]
pub struct OperOptions {
    /// `LPTOT`, `LPSURF`, `LPSTRP`, `LPELE`: what `X` prints by default.
    pub print: [bool; 4],
    /// `LPHINGE`: hinge moments printed by default.
    pub print_hinges: bool,
    /// `LPDERIV`: derivatives printed by default.
    pub print_derivatives: bool,
    /// `LTRFORCE`: forces on the trailing legs.
    pub trailing_leg_forces: bool,
    /// `LVISC`: profile drag in the forces.
    pub viscous: bool,
    /// `LBFORCE`: body forces in the totals; AVL never reads it, so it
    /// changes nothing.
    pub body_forces: bool,
    /// `LNFLD_WV`: near-field forces with the bodies' induced velocity.
    pub near_field_body_velocity: bool,
    /// `LNASA_SA` and `LSA_RATES`.
    pub axes: AxisOptions,
    /// `IZSYM`: Z symmetry flag (-1 free surface, 0 none, 1 ground).
    pub izsym: i32,
    /// `ZSYM`: the symmetry plane's z.
    pub zsym: f64,
    /// `SAXFR`: chordwise fraction of the spanwise reference axis.
    pub span_axis: f64,
    /// The force options when `S` was last answered, until OPER has followed
    /// it: AVL's `S` runs `AERO` at once, so the forces of the solution
    /// already found change with the axis and with a `T`, `V` or `N` before
    /// it (T2784).
    pub axis_forces: Option<ForceOptions>,
    /// `S`, `CC`, `CW` or `CS` was answered, until OPER has followed it:
    /// each runs `ENCALC`, also for the value it has, which makes the
    /// normals again with the design changes of `DE` in them (T3132).
    pub normals_again: bool,
    /// `Z`, `CC`, `CW` or `CS` was answered, until OPER has followed it:
    /// each drops the setup and the solution, also for the value it has
    /// (T3132).
    pub setup_again: bool,
    /// `Z`, `CC` or `CS` was answered, until OPER has followed it: each
    /// drops what the off-body survey built; `CW` forgets to (T3133).
    pub survey_again: bool,
    /// `VRCOREC`, `VRCOREW`, `SRCORE`.
    pub cores: [f64; 3],
    /// VOLAR's own (T1063, item `AD`, off by default): `ST` also prints
    /// the alpha-dot derivatives ([`crate::operx::alpha_dot_listing`]).
    pub alpha_dot: bool,
    /// VOLAR's own (T1065, item `RT`, off by default): MODE's `N` and `C`
    /// build the system with the alpha-dot and beta-dot terms
    /// ([`volar_dyn::lagterms::with_rate_terms`]).
    pub rate_terms: bool,
    /// VOLAR's own (T1318, item `LA`, off by default): the `AD` block and
    /// the `RT` systems measure the wake lag along the freestream
    /// ([`crate::lag::lag_distances_along`], [`crate::lag::lag_distances_toward`])
    /// instead of x.
    pub lag_along: bool,
    /// VOLAR's own (T1334, item `LP`, empty by default): the `AD` block and
    /// the `RT` systems take their lags from these (upstream, downstream)
    /// surface-name pairs ([`crate::lag::lag_distances_named`]) instead
    /// of the components; with pairs set, `LA` has no effect.
    pub lag_pairs: Vec<(String, String)>,
    /// VOLAR's own (T1120, item `PO`, off by default): `X`, `XX` and MODE take
    /// the strips' profile drag and pitching moment from the case's side file
    /// of section polars ([`crate::polar::PolarSession`]), also with `V` off.
    pub polars: bool,
    /// The `.avl` file's surface names (trailing blanks dropped), against
    /// which `LP` checks its names.
    pub surface_names: Vec<String>,
}

impl OperOptions {
    /// AVL's values after loading `file` (`DEFINI`, then `INPUT`): the
    /// print flags off but the totals, body forces on, trailing-leg and
    /// near-field options off, both axis flags on, the file's Z symmetry,
    /// the axis at 0.25 and cores 0, 2, 1 (or the file's `CORE` line).
    /// Profile drag is on when a surface or section has a `CDCL` polar
    /// (`INPUT` sets `LVISC` then).
    // Ported from AVL 3.52 avl.f: DEFINI
    #[must_use]
    pub fn new(file: &AvlFile) -> Self {
        let h = &file.header;
        let planes = image_planes(h);
        let core = h.core_used();
        let viscous = file
            .surfaces
            .iter()
            .any(|s| s.cdcl.is_some() || s.sections.iter().any(|c| c.cdcl.is_some()));
        Self {
            print: [true, false, false, false],
            print_hinges: false,
            print_derivatives: false,
            trailing_leg_forces: false,
            viscous,
            body_forces: true,
            near_field_body_velocity: false,
            axes: AxisOptions::default(),
            izsym: planes.izsym,
            zsym: planes.zsym,
            span_axis: 0.25,
            axis_forces: None,
            normals_again: false,
            setup_again: false,
            survey_again: false,
            cores: [core.chord_factor, core.width_factor, source_core(h)],
            alpha_dot: false,
            rate_terms: false,
            lag_along: false,
            lag_pairs: Vec::new(),
            polars: false,
            surface_names: file
                .surfaces
                .iter()
                .map(|s| s.name.trim_end_matches(' ').to_string())
                .collect(),
        }
    }

    /// What a top-level `LOAD` of `file` changes (T2786): `INPUT` sets the Z
    /// symmetry and the profile drag from the file, and the cores only from
    /// a `CORE` line; the other choices of the session stay.
    // Ported from AVL 3.52 ainput.f: INPUT
    pub fn load(&mut self, file: &AvlFile) {
        let new = Self::new(file);
        self.viscous = new.viscous;
        self.izsym = new.izsym;
        self.zsym = new.zsym;
        if file.header.core.is_some() {
            self.cores = new.cores;
        }
        self.surface_names = new.surface_names;
        self.axis_forces = None;
        self.normals_again = false;
        self.setup_again = false;
        self.survey_again = false;
    }

    /// `LNASA_SA` and `LSA_RATES` for a solver session.
    #[must_use]
    pub fn axis_options(&self) -> AxisOptions {
        self.axes
    }

    /// What `T`, `V` and `N` make the forces include (T991), for
    /// [`crate::exec::Session::set_force_options`]. `B` is not there: AVL
    /// shows `LBFORCE` and says what it switches, but computes the same
    /// forces either way.
    #[must_use]
    pub fn force_options(&self) -> ForceOptions {
        ForceOptions {
            trailing_legs: self.trailing_leg_forces,
            viscous: self.viscous,
            near_field: if self.near_field_body_velocity {
                NearField::Total
            } else {
                NearField::Horseshoes
            },
        }
    }
}

/// `UP:DOWN,UP:DOWN,...`: the pairs as `LP` and `--lag-pairs` write them.
#[must_use]
pub fn pairs_text(pairs: &[(String, String)]) -> String {
    pairs
        .iter()
        .map(|(u, d)| format!("{u}:{d}"))
        .collect::<Vec<_>>()
        .join(",")
}

/// `LP`'s argument (T1334): comma-separated `UPSTREAM:DOWNSTREAM` pairs
/// of surface names, each name one of `names`. `Err` with VOLAR's message:
/// the format, or the first name no surface has (the text of
/// [`crate::lag::lag_distances_named`]'s error).
///
/// # Errors
/// As above.
pub fn parse_lag_pairs(text: &str, names: &[String]) -> Result<Vec<(String, String)>, String> {
    let mut out = Vec::new();
    for item in text.split(',') {
        match item.trim_matches(' ').split_once(':') {
            Some((a, b)) if !a.is_empty() && !b.is_empty() && !b.contains(':') => {
                out.push((a.to_string(), b.to_string()));
            }
            _ => return Err("LP takes UPSTREAM:DOWNSTREAM surface names, comma-separated".into()),
        }
    }
    for (u, d) in &out {
        for n in [u, d] {
            if !names.contains(n) {
                return Err(format!("no surface named \"{n}\""));
            }
        }
    }
    Ok(out)
}

/// `L2`.
fn l2(b: bool) -> &'static str {
    if b { " T" } else { " F" }
}

/// `OPTGET`'s listing (format 1110), from the blank line of its `/`.
// Ported from AVL 3.52 aoper.f: OPTGET (format 1110; GETSA)
#[must_use]
pub fn options_listing(o: &OperOptions) -> String {
    // GETSA's SATYPE and the rate-axis text, both CHARACTER*50.
    let sa = if o.axes.standard_axes {
        "Standard axis orientation,  X fwd, Z down"
    } else {
        "Geometric axis orientation,  X aft, Z up  "
    };
    let rot = if o.axes.stability_axis_rates {
        "Rates,moments about Stability Axes, X along Vinf"
    } else {
        "Rates,moments about Body Axes, X along geometric X axis"
    };
    let c50 = |s: &str| format!("{:<50}", s.chars().take(50).collect::<String>());
    let p = &o.print;
    // VOLAR's own switches, listed only while on so AVL's listing stays
    // byte for byte AVL's.
    let mut volar = String::new();
    if o.alpha_dot {
        volar += "    AD alpha-dot block after ST (VOLAR):  T\n";
    }
    if o.rate_terms {
        volar += "    RT rate terms in MODE's system (VOLAR):  T\n";
    }
    if o.lag_along {
        volar += "    LA lags along the freestream (VOLAR):  T\n";
    }
    if !o.lag_pairs.is_empty() {
        volar += &format!("    LP lag pairs (VOLAR):  {}\n", pairs_text(&o.lag_pairs));
    }
    if o.polars {
        volar += "    PO section polars in the forces (VOLAR):  T\n";
    }
    let avl = format!(
        "\n   ======================================\n    P rint default output for...\n        total     :  {}\n        surfaces  :  {}\n        strips    :  {}\n        elements  :  {}\n\n    H inge mom. output:  {}\n    D erivative output:  {}\n\n    T rail.leg forces :  {}\n    V iscous forces   :  {}\n    B ody forces      :  {}\n    N ear-field forces:  {}\n\n    A xis orient. :  {}\n    R ate,mom axes:  {}\n    Z  symmetry   :  {} @ Z ={}\n    S pan axis x/c:  {}\n    CC core vortex radius/chord ratio:  {}\n    CW core radius/stripwidth ratio:  {}\n    CS source-doublet core/radius ratio:  {}\n",
        l2(p[0]),
        l2(p[1]),
        l2(p[2]),
        l2(p[3]),
        l2(o.print_hinges),
        l2(o.print_derivatives),
        l2(o.trailing_leg_forces),
        l2(o.viscous),
        l2(o.body_forces),
        l2(o.near_field_body_velocity),
        c50(sa),
        c50(rot),
        fortran_i(i64::from(o.izsym), 2),
        fortran_f(o.zsym, 10, 4),
        fortran_f(o.span_axis, 10, 4),
        fortran_f(o.cores[0], 10, 5),
        fortran_f(o.cores[1], 10, 5),
        fortran_f(o.cores[2], 10, 5),
    );
    avl + &volar
}

/// `GETLGV` of up to `n` logical values (`T`/`F`, with or without a
/// leading `.`, any letters after; `r*` repeats): `Err` when an item is
/// not a logical. A null item is `None`.
// Ported from AVL 3.52 userio.f: GETLGV
fn getlgv(input: &str, n: usize) -> Result<Vec<Option<bool>>, ()> {
    let text: String = input.chars().take(128).collect();
    let text = text.split('!').next().unwrap_or("");
    // GETLGV's count: blanks skipped, each comma one item, each other
    // token one item.
    let b: Vec<char> = text.chars().collect();
    let mut count = 0;
    let mut k = 0;
    while k < b.len() {
        match b[k] {
            ' ' => k += 1,
            ',' => {
                count += 1;
                k += 1;
            }
            _ => {
                count += 1;
                while k < b.len() && b[k] != ' ' && b[k] != ',' {
                    k += 1;
                }
                k += 1;
            }
        }
    }
    let n = count.min(n);
    // The list-directed READ of n logicals.
    let mut out = Vec::new();
    let mut i = 0;
    let mut after_value = false;
    while out.len() < n {
        while i < b.len() && b[i] == ' ' {
            i += 1;
        }
        if i >= b.len() {
            // An internal record that ends early: gfortran's end-of-file
            // error, which GETLGV's ERR= branch does not catch; VOLAR
            // refuses the line.
            return Err(());
        }
        match b[i] {
            ',' => {
                if after_value {
                    after_value = false;
                } else {
                    out.push(None);
                }
                i += 1;
            }
            '/' => break,
            _ => {
                let start = i;
                while i < b.len() && !matches!(b[i], ' ' | ',' | '/') {
                    i += 1;
                }
                let token: String = b[start..i].iter().collect();
                let (repeat, value) = match token.split_once('*') {
                    Some((r, v)) if !r.is_empty() && r.chars().all(|c| c.is_ascii_digit()) => {
                        (r.parse::<usize>().map_err(|_| ())?, v.to_string())
                    }
                    _ => (1, token),
                };
                let v = if value.is_empty() {
                    None
                } else {
                    let v = value.strip_prefix('.').unwrap_or(&value);
                    match v.chars().next().map(|c| c.to_ascii_uppercase()) {
                        Some('T') => Some(true),
                        Some('F') => Some(false),
                        _ => return Err(()),
                    }
                };
                for _ in 0..repeat {
                    if out.len() < n {
                        out.push(v);
                    }
                }
                after_value = true;
            }
        }
    }
    Ok(out)
}

/// A list-directed `READ(*,*)` of one item over as many lines as it
/// needs: `Ok(None)` for a null value, `Err(Some(()))` for the `ERR=`
/// branch, `Err(None)` when the input ends.
pub(crate) fn read_one<'i>(
    item: Item,
    input: &mut impl Iterator<Item = &'i str>,
) -> Result<Option<f64>, Option<()>> {
    let mut records: Vec<&str> = Vec::new();
    loop {
        records.push(input.next().ok_or(None)?);
        match read_items_from_records(&records, &[item]) {
            Ok((f, _)) => return Ok(f[0].value),
            Err(RecordsError::End) => {}
            Err(_) => return Err(Some(())),
        }
    }
}

/// OPER's `O` menu, replayed line by line from its listing to the blank
/// line that leaves it; the terminal text is appended to `out`. As AVL:
/// `A`, `R`, `H`, `D` toggle silently, `V`, `B`, `N`, `T` toggle and say
/// so; `P` sets the four print flags from its line or asks ("Enter print
/// flags T/F ..."; a blank answer keeps them, a line that is not logical
/// asks again); `Z` shows the symmetry and reads the flag and, for a
/// nonzero flag, the plane's z with list-directed reads (blank lines are
/// skipped; a bad value goes back to the menu unchanged); `S`, `CC`, `CW`,
/// `CS` take the value from the line or ask with the current one (a blank
/// answer keeps it, a bad line goes back to the menu) and store it
/// clamped as AVL does; anything else is "Item not recognized".
///
/// Where AVL's result is undefined VOLAR picks: a null logical or `Z` flag
/// keeps the current value (AVL reads a stale local), a null argument of
/// `S`, `CC`, `CW`, `CS` asks, and a `P` line with fewer logicals than its
/// own count (after a `/`... ) is refused and asked again.
///
/// VOLAR's own items `AD` (T1063), `RT` (T1065) and `LA` (T1318) toggle
/// [`OperOptions::alpha_dot`], [`OperOptions::rate_terms`] and
/// [`OperOptions::lag_along`] and say so in a VOLAR line; the listing
/// names each only while it is on. `LP` (T1334) sets
/// [`OperOptions::lag_pairs`] from its argument ([`parse_lag_pairs`]),
/// clears them without one, and keeps them after a bad argument, saying
/// why. `PO` (T1120) toggles [`OperOptions::polars`].
///
/// # Errors
/// [`InputEnded`] when the input ends while AVL waits for a line.
// Ported from AVL 3.52 aoper.f: OPTGET
pub fn options_menu<'i>(
    o: &mut OperOptions,
    input: &mut impl Iterator<Item = &'i str>,
    out: &mut String,
) -> Result<(), InputEnded> {
    let line = |input: &mut dyn Iterator<Item = &'i str>| input.next().ok_or(InputEnded);
    let say = |out: &mut String, s: &str| {
        out.push(' ');
        out.push_str(s);
        out.push('\n');
    };
    loop {
        out.push_str(&options_listing(o));
        out.push_str("\n ..Select item to change   c>  ");
        let (com, arg) = askc_split(line(input)?);
        let toggle = |b: &mut bool| *b = !*b;
        match com.as_str() {
            "    " => return Ok(()),
            // VOLAR's own (T1063).
            "AD  " => {
                toggle(&mut o.alpha_dot);
                say(
                    out,
                    if o.alpha_dot {
                        "VOLAR: ST will also print the alpha-dot derivatives"
                    } else {
                        "VOLAR: ST will not print the alpha-dot derivatives"
                    },
                );
            }
            // VOLAR's own (T1065).
            "RT  " => {
                toggle(&mut o.rate_terms);
                say(
                    out,
                    if o.rate_terms {
                        "VOLAR: MODE's system will include the alpha-dot and beta-dot terms"
                    } else {
                        "VOLAR: MODE's system will not include the alpha-dot and beta-dot terms"
                    },
                );
            }
            // VOLAR's own (T1318).
            "LA  " => {
                toggle(&mut o.lag_along);
                say(
                    out,
                    if o.lag_along {
                        "VOLAR: the wake lags will be measured along the freestream"
                    } else {
                        "VOLAR: the wake lags will be measured in x"
                    },
                );
            }
            // VOLAR's own (T1120).
            "PO  " => {
                toggle(&mut o.polars);
                say(
                    out,
                    if o.polars {
                        "VOLAR: forces will include the section polars"
                    } else {
                        "VOLAR: forces will not include the section polars"
                    },
                );
            }
            // VOLAR's own (T1334).
            "LP  " => {
                if arg.is_empty() {
                    o.lag_pairs.clear();
                    say(out, "VOLAR: the wake lags will come from the components");
                } else {
                    match parse_lag_pairs(&arg, &o.surface_names) {
                        Ok(p) => {
                            o.lag_pairs = p;
                            say(
                                out,
                                &format!(
                                    "VOLAR: the wake lags will come from the pairs {}",
                                    pairs_text(&o.lag_pairs)
                                ),
                            );
                        }
                        Err(e) => say(out, &format!("VOLAR: {e}; lag pairs unchanged")),
                    }
                }
            }
            "A   " => toggle(&mut o.axes.standard_axes),
            "R   " => toggle(&mut o.axes.stability_axis_rates),
            "H   " => toggle(&mut o.print_hinges),
            "D   " => toggle(&mut o.print_derivatives),
            "V   " => {
                toggle(&mut o.viscous);
                say(
                    out,
                    if o.viscous {
                        "Forces will include profile drag"
                    } else {
                        "Forces will not include profile drag"
                    },
                );
            }
            "B   " => {
                toggle(&mut o.body_forces);
                say(
                    out,
                    if o.body_forces {
                        "Forces will include body forces"
                    } else {
                        "Forces will not include body forces"
                    },
                );
            }
            "N   " => {
                toggle(&mut o.near_field_body_velocity);
                say(
                    out,
                    if o.near_field_body_velocity {
                        "Near-field forces will include body ind. vel."
                    } else {
                        "Near-field forces only use h.v. ind. vel."
                    },
                );
            }
            "T   " => {
                toggle(&mut o.trailing_leg_forces);
                say(
                    out,
                    if o.trailing_leg_forces {
                        "Forces on trailing legs will be included"
                    } else {
                        "Forces on trailing legs will not be included"
                    },
                );
            }
            "P   " => {
                let mut text = arg;
                loop {
                    if !text.starts_with(' ')
                        && !text.is_empty()
                        && let Ok(v) = getlgv(&text, 4)
                    {
                        for (k, f) in v.iter().enumerate() {
                            if let Some(f) = f {
                                o.print[k] = *f;
                            }
                        }
                        break;
                    }
                    out.push_str(" Enter print flags T/F (total,surf,strip,elem): ");
                    // COMARG is CHARACTER*80.
                    let l: String = line(input)?.chars().take(80).collect();
                    if l.trim_matches(' ').is_empty() {
                        break;
                    }
                    text = l;
                }
            }
            "Z   " => {
                out.push_str("  \n Currently:\n");
                match o.izsym {
                    0 => out.push_str(" Z Symmetry: No symmetry assumed\n"),
                    i if i > 0 => out.push_str(&format!(
                        " Z Symmetry: Ground plane at Zsym ={}\n",
                        fortran_f(o.zsym, 10, 4)
                    )),
                    _ => out.push_str(&format!(
                        " Z Symmetry: Free surface at Zsym ={}\n",
                        fortran_f(o.zsym, 10, 4)
                    )),
                }
                out.push_str(" Enter symmetry flag: -1 Free surface\n                       0 no Z symmetry\n                       1 Ground plane\n");
                let flag = match read_one(Item::Integer, input) {
                    Ok(v) => v.map_or(o.izsym, |v| {
                        #[allow(clippy::cast_possible_truncation)]
                        let i = v as i32;
                        i
                    }),
                    Err(None) => return Err(InputEnded),
                    Err(Some(())) => continue,
                };
                let mut z = 0.0;
                if flag != 0 {
                    out.push_str(" Enter Z for symmetry plane: ");
                    z = match read_one(Item::Real, input) {
                        Ok(v) => v.unwrap_or(0.0),
                        Err(None) => return Err(InputEnded),
                        Err(Some(())) => continue,
                    };
                }
                o.izsym = flag;
                o.zsym = z;
                o.setup_again = true;
                o.survey_again = true;
            }
            "S   " | "CC  " | "CW  " | "CS  " => {
                let (current, prompt, d) = match com.as_str() {
                    "S   " => (o.span_axis, " Enter x/c location of spanwise ref. axis:", 4),
                    "CC  " => (o.cores[0], " Enter core vortex radius/strip chord:", 5),
                    "CW  " => (o.cores[1], " Enter core vortex radius/strip width:", 5),
                    _ => (o.cores[2], " Enter core source radius/strip width:", 5),
                };
                let given = getflt_fields(&arg, 1)
                    .ok()
                    .and_then(|f| f.first().and_then(|x| x.value));
                let value = match given {
                    Some(v) => v,
                    None => {
                        out.push_str(&format!("\n{prompt}{}\n", fortran_f(current, 10, d)));
                        // READR: 80 characters, GETFLT of up to 40 values.
                        let l: String = line(input)?.chars().take(80).collect();
                        match getflt_fields(&l, 40) {
                            Ok(f) => f.first().and_then(|x| x.value).unwrap_or(current),
                            Err(_) => continue,
                        }
                    }
                };
                o.normals_again = true;
                o.setup_again |= com != "S   ";
                o.survey_again |= com == "CC  " || com == "CS  ";
                match com.as_str() {
                    "S   " => {
                        o.span_axis = clamp_span_axis(value);
                        o.axis_forces = Some(o.force_options());
                    }
                    "CC  " => o.cores[0] = clamp_core(CoreItem::Chord, value),
                    "CW  " => o.cores[1] = clamp_core(CoreItem::Width, value),
                    _ => o.cores[2] = clamp_core(CoreItem::Source, value),
                }
            }
            _ => say(out, "Item not recognized"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn getlgv_reads_like_avl() {
        let t = Some(true);
        let f = Some(false);
        assert_eq!(getlgv("f,,t", 4), Ok(vec![f, None, t]));
        assert_eq!(getlgv(".true. f", 4), Ok(vec![t, f]));
        // GETLGV counts two items, so the repeat fills both.
        assert_eq!(getlgv("2*t f", 4), Ok(vec![t, t]));
        assert_eq!(getlgv("Tx fALSE", 4), Ok(vec![t, f]));
        assert_eq!(getlgv("t t t t t", 4), Ok(vec![t, t, t, t]));
        assert_eq!(getlgv("t / f", 4), Ok(vec![t]));
        assert_eq!(getlgv("t ! f", 4), Ok(vec![t]));
        assert_eq!(getlgv("", 4), Ok(vec![]));
        assert_eq!(getlgv("x", 4), Err(()));
        assert_eq!(getlgv("t 1", 4), Err(()));
    }

    #[test]
    fn read_one_skips_blank_lines_and_stops_at_errors() {
        let mut it = ["", "  ", "3 x"].into_iter();
        assert_eq!(read_one(Item::Integer, &mut it), Ok(Some(3.0)));
        assert_eq!(it.next(), None);
        let mut it = ["1.5"].into_iter();
        assert_eq!(read_one(Item::Integer, &mut it), Err(Some(())));
        let mut it = ["", ""].into_iter();
        assert_eq!(read_one(Item::Real, &mut it), Err(None));
        let mut it = [","].into_iter();
        assert_eq!(read_one(Item::Real, &mut it), Ok(None));
    }
}
