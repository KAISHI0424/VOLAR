//! Validation case files (T1598, improvement plan V1): a TOML description
//! of one case of `reference/theory/validation/`, read by the validation
//! runner. A VOLAR addition, not in AVL.
//!
//! ```toml
//! [case]
//! name = "Elliptic wing, aspect ratio 8"
//! model = "elliptic-ar8.avl"      # next to the file
//! kind = "analytic"               # "analytic", "computed" or "measured"
//! source = "..."                  # required
//! alpha = [0, 2]                  # degrees; at least two angles
//! options = ["alpha_dot"]         # optional: VOLAR's improved models (T1600)
//! chordwise = [1, 2, 4]           # optional: vortices along the chord to compare (T3435)
//!
//! [[expect]]
//! quantity = "CLa"                # "CLa", "Cma", "e", "Xnp" or "Cmq+Cmad"
//! value = 4.9058
//! band = 0.03                     # relative, above 0
//! source = "..."                  # optional, the value's own source
//! ```

use crate::avl::CHORD_VORTEX_LIMIT;
use toml::Spanned;
use toml::de::{DeTable, DeValue};

/// The quantities a case may check.
pub const QUANTITIES: [&str; 5] = ["CLa", "Cma", "e", "Xnp", "Cmq+Cmad"];

/// What a case may switch on beside AVL's own answer (T1600). The forces on
/// the trailing legs (AVL's option `T`) are not here: without sideslip they
/// push only sideways, in pairs that cancel, and change no quantity.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Improvement {
    /// `alpha_dot`: the pitching moment of a changing angle of attack, from
    /// the lag of the wake.
    AlphaDot,
    /// `body_velocity`: the bodies' velocity at the wing's vortices.
    BodyVelocity,
}

impl Improvement {
    /// Every one, in the order of the message about an unknown name.
    pub const ALL: [Self; 2] = [Self::AlphaDot, Self::BodyVelocity];

    /// Its name in a case file.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::AlphaDot => "alpha_dot",
            Self::BodyVelocity => "body_velocity",
        }
    }
}

/// A parsed validation case.
#[derive(Debug, Clone, PartialEq)]
pub struct ValidationCase {
    /// The case's name.
    pub name: String,
    /// The `.avl` file, relative to the case file's folder.
    pub model: String,
    /// Whether the expected values come from a formula, another method or measurement.
    pub kind: Kind,
    /// Where the case comes from.
    pub source: String,
    /// The angles of attack to solve, degrees.
    pub alpha: Vec<f64>,
    /// The improved models of the page's second column, in file order (T1600).
    pub options: Vec<Improvement>,
    /// Counts of vortices along the chord of every surface, at which the page
    /// gives the quantities again, in file order (T3435).
    pub chordwise: Vec<i32>,
    /// The checked quantities, in file order.
    pub expect: Vec<Expect>,
}

/// Where a case's numbers come from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// A formula.
    Analytic,
    /// Another method's converged numbers (T1599).
    Computed,
    /// Wind-tunnel or flight data.
    Measured,
}

/// One checked quantity.
#[derive(Debug, Clone, PartialEq)]
pub struct Expect {
    /// One of [`QUANTITIES`].
    pub quantity: String,
    /// The expected value.
    pub value: f64,
    /// The relative band the result may lie in.
    pub band: f64,
    /// The value's own source, if it has one.
    pub source: Option<String>,
    /// The line of its `[[expect]]` header, from 1.
    pub line: usize,
}

/// Why [`parse_case`] refused a file: the line (from 1) and what was
/// wrong there.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CaseError {
    /// The line, from 1 (0: the whole file).
    pub line: usize,
    /// What was wrong.
    pub message: String,
}

impl std::fmt::Display for CaseError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "line {}: {}", self.line, self.message)
    }
}

impl std::error::Error for CaseError {}

/// A table entry: its key, its value and the key's byte offset.
type Entry<'i> = (&'i str, &'i Spanned<DeValue<'i>>, usize);

struct Ctx<'t> {
    text: &'t str,
}

impl Ctx<'_> {
    fn line(&self, offset: usize) -> usize {
        1 + self.text.as_bytes()[..offset.min(self.text.len())]
            .iter()
            .filter(|&&b| b == b'\n')
            .count()
    }

    fn err<T>(&self, offset: usize, message: impl Into<String>) -> Result<T, CaseError> {
        Err(CaseError {
            line: self.line(offset),
            message: message.into(),
        })
    }

    fn string(&self, key: &str, v: &Spanned<DeValue<'_>>) -> Result<String, CaseError> {
        match v.get_ref() {
            DeValue::String(s) if !s.trim().is_empty() => Ok(s.to_string()),
            _ => self.err(
                v.span().start,
                format!("`{key}` must be a non-empty string"),
            ),
        }
    }

    fn number(&self, key: &str, v: &Spanned<DeValue<'_>>) -> Result<f64, CaseError> {
        let x = match v.get_ref() {
            DeValue::Integer(i) => i64::from_str_radix(&i.as_str().replace('_', ""), i.radix())
                .ok()
                .map(|n| n as f64),
            DeValue::Float(f) => f.as_str().replace('_', "").parse::<f64>().ok(),
            _ => None,
        };
        match x {
            Some(x) if x.is_finite() => Ok(x),
            _ => self.err(v.span().start, format!("`{key}` must be a finite number")),
        }
    }

    /// A table's entries in file order, unknown keys refused.
    fn entries<'i>(
        &self,
        t: &'i DeTable<'i>,
        name: &str,
        known: &[&str],
    ) -> Result<Vec<Entry<'i>>, CaseError> {
        let mut items: Vec<_> = t.iter().collect();
        items.sort_by_key(|(k, _)| k.span().start);
        items
            .into_iter()
            .map(|(k, v)| {
                let key: &str = k.get_ref().as_ref();
                if known.contains(&key) {
                    Ok((key, v, k.span().start))
                } else {
                    self.err(k.span().start, format!("unknown key `{key}` in {name}"))
                }
            })
            .collect()
    }
}

/// The `options` list `v`.
fn improvements(cx: &Ctx<'_>, v: &Spanned<DeValue<'_>>) -> Result<Vec<Improvement>, CaseError> {
    let DeValue::Array(list) = v.get_ref() else {
        return cx.err(v.span().start, "`options` must be a list of names");
    };
    let mut out = Vec::new();
    for x in list {
        let at = x.span().start;
        let name = cx.string("options", x)?;
        let Some(option) = Improvement::ALL.into_iter().find(|o| o.name() == name) else {
            let known = Improvement::ALL.map(Improvement::name).join(", ");
            return cx.err(at, format!("unknown option \"{name}\" (known: {known})"));
        };
        if out.contains(&option) {
            return cx.err(at, format!("option \"{name}\" given twice"));
        }
        out.push(option);
    }
    Ok(out)
}

/// The `chordwise` list `v`: rising counts that a surface may have.
fn counts(cx: &Ctx<'_>, v: &Spanned<DeValue<'_>>) -> Result<Vec<i32>, CaseError> {
    let DeValue::Array(list) = v.get_ref() else {
        return cx.err(v.span().start, "`chordwise` must be a list of numbers");
    };
    let mut out: Vec<i32> = Vec::new();
    for x in list {
        let n = cx.number("chordwise", x)?;
        if n.fract() != 0.0 || !(1.0..=f64::from(CHORD_VORTEX_LIMIT)).contains(&n) {
            let message =
                format!("`chordwise` must be whole numbers from 1 to {CHORD_VORTEX_LIMIT}");
            return cx.err(x.span().start, message);
        }
        let n = n as i32;
        if out.last().is_some_and(|&last| last >= n) {
            return cx.err(x.span().start, "`chordwise` must rise");
        }
        out.push(n);
    }
    Ok(out)
}

/// Parses a validation case file.
///
/// # Errors
/// [`CaseError`] with the line and the reason: TOML syntax, a missing
/// `[case]` table or required key, an unknown key, a wrong type, an
/// unknown `kind`, `quantity` or option, an option given twice, fewer than two angles, a band not above
/// 0, or no `[[expect]]` table.
pub fn parse_case(text: &str) -> Result<ValidationCase, CaseError> {
    let cx = Ctx { text };
    let doc = DeTable::parse(text).map_err(|e| CaseError {
        line: cx.line(e.span().map_or(0, |s| s.start)),
        message: e.message().to_string(),
    })?;
    let top = cx.entries(doc.get_ref(), "the file", &["case", "expect"])?;
    let case = top.iter().find(|e| e.0 == "case");
    let Some((_, cv, at)) = case else {
        return Err(CaseError {
            line: 0,
            message: "missing [case] table".to_string(),
        });
    };
    let DeValue::Table(ct) = cv.get_ref() else {
        return cx.err(*at, "`case` must be a table");
    };
    let (mut name, mut model, mut kind, mut source, mut alpha) = (None, None, None, None, None);
    let (mut options, mut chordwise) = (Vec::new(), Vec::new());
    let known = [
        "name",
        "model",
        "kind",
        "source",
        "alpha",
        "options",
        "chordwise",
    ];
    for (k, v, _) in cx.entries(ct, "[case]", &known)? {
        match k {
            "name" => name = Some(cx.string(k, v)?),
            "model" => model = Some(cx.string(k, v)?),
            "source" => source = Some(cx.string(k, v)?),
            "kind" => {
                kind = Some(match cx.string(k, v)?.as_str() {
                    "analytic" => Kind::Analytic,
                    "computed" => Kind::Computed,
                    "measured" => Kind::Measured,
                    other => {
                        return cx.err(
                            v.span().start,
                            format!("`kind` must be \"analytic\", \"computed\" or \"measured\", not \"{other}\""),
                        );
                    }
                });
            }
            "options" => options = improvements(&cx, v)?,
            "chordwise" => chordwise = counts(&cx, v)?,
            _ => {
                let DeValue::Array(a) = v.get_ref() else {
                    return cx.err(v.span().start, "`alpha` must be a list of numbers");
                };
                let list = a
                    .iter()
                    .map(|x| cx.number("alpha", x))
                    .collect::<Result<Vec<f64>, _>>()?;
                if list.len() < 2 {
                    return cx.err(v.span().start, "`alpha` needs at least two angles");
                }
                alpha = Some(list);
            }
        }
    }
    let missing = |key: &str| CaseError {
        line: cx.line(*at),
        message: format!("[case] needs `{key}`"),
    };
    let name = name.ok_or_else(|| missing("name"))?;
    let model = model.ok_or_else(|| missing("model"))?;
    let kind = kind.ok_or_else(|| missing("kind"))?;
    let source = source.ok_or_else(|| missing("source"))?;
    let alpha = alpha.ok_or_else(|| missing("alpha"))?;
    let mut expect = Vec::new();
    if let Some((_, ev, at)) = top.iter().find(|e| e.0 == "expect") {
        let DeValue::Array(list) = ev.get_ref() else {
            return cx.err(*at, "`expect` must be [[expect]] tables");
        };
        for item in list {
            let DeValue::Table(t) = item.get_ref() else {
                return cx.err(item.span().start, "`expect` must be [[expect]] tables");
            };
            let line = cx.line(item.span().start);
            let (mut quantity, mut value, mut band, mut src) = (None, None, None, None);
            for (k, v, _) in
                cx.entries(t, "[[expect]]", &["quantity", "value", "band", "source"])?
            {
                match k {
                    "quantity" => {
                        let q = cx.string(k, v)?;
                        if !QUANTITIES.contains(&q.as_str()) {
                            return cx.err(
                                v.span().start,
                                format!(
                                    "unknown quantity \"{q}\" (known: {})",
                                    QUANTITIES.join(", ")
                                ),
                            );
                        }
                        quantity = Some(q);
                    }
                    "value" => value = Some(cx.number(k, v)?),
                    "band" => {
                        let b = cx.number(k, v)?;
                        if b <= 0.0 {
                            return cx.err(v.span().start, "`band` must be above 0");
                        }
                        band = Some(b);
                    }
                    _ => src = Some(cx.string(k, v)?),
                }
            }
            let missing = |key: &str| CaseError {
                line,
                message: format!("[[expect]] needs `{key}`"),
            };
            expect.push(Expect {
                quantity: quantity.ok_or_else(|| missing("quantity"))?,
                value: value.ok_or_else(|| missing("value"))?,
                band: band.ok_or_else(|| missing("band"))?,
                source: src,
                line,
            });
        }
    }
    if expect.is_empty() {
        return Err(CaseError {
            line: 0,
            message: "no [[expect]] table".to_string(),
        });
    }
    Ok(ValidationCase {
        name,
        model,
        kind,
        source,
        alpha,
        options,
        chordwise,
        expect,
    })
}
