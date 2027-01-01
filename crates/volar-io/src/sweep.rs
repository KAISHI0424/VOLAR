//! Sweep files: a TOML description of a parametric sweep (improvement plan
//! B4b; the format Kaishi chose in T794). A VOLAR addition: AVL has no such
//! file. The layout is described in `docs/sweep.md`:
//!
//! ```toml
//! [sweep]
//! model = "b737.avl"      # required
//! mass = "b737.mass"      # optional
//! run = "b737.run"        # optional
//! case = 1                # optional run case, from 1
//! sampling = "factorial"  # "factorial" (default), "zip" or "lhs"
//! samples = 20            # "lhs" only: number of samples
//! seed = 7                # "lhs" only: random seed
//! max_points = 10000      # optional: refuse larger sweeps
//! fast = false            # optional: solve on the fast path
//!
//! [[parameter]]
//! path = "alpha"
//! values = [0, 2, 4]      # or start/stop with count or step
//!
//! [output]
//! columns = ["CL", "CD", "Cm"]
//! csv = "out.csv"
//! ```

use crate::run::pull_up::PullUp;
use toml::Spanned;
use toml::de::{DeTable, DeValue};

/// A parsed sweep file.
#[derive(Debug, Clone, PartialEq)]
pub struct SweepFile {
    /// The `.avl` file.
    pub model: String,
    /// The mass file, if given.
    pub mass: Option<String>,
    /// T1738: the line of `model`, from 1.
    pub model_line: usize,
    /// T1737: the line of `mass`, from 1 (0 when not given).
    pub mass_line: usize,
    /// T1737: the line of `run`, from 1 (0 when not given).
    pub run_line: usize,
    /// The run file, if given.
    pub run: Option<String>,
    /// The run case, from 1, if given.
    pub case: Option<usize>,
    /// T3959: how many times the weight every point's lift is (`load_factor`),
    /// if given: a pull-up from level flight at the run case's speed, as
    /// `volar trim --load-factor` trims it.
    pub load_factor: Option<f64>,
    /// The line of `load_factor`, from 1 (0 when not given).
    pub load_factor_line: usize,
    /// How the parameters' values combine.
    pub sampling: Sampling,
    /// The swept parameters, in file order.
    pub parameters: Vec<Parameter>,
    /// The output columns (empty when not given).
    pub columns: Vec<String>,
    /// The line of each output column, from 1.
    pub column_lines: Vec<usize>,
    /// The model paths whose sensitivity columns follow the outputs
    /// (`[output]` `sensitivities`, T804; empty when not given).
    pub sensitivities: Vec<String>,
    /// The line of each sensitivity path, from 1.
    pub sensitivity_lines: Vec<usize>,
    /// T1559: the steps the sensitivities are taken with.
    pub sensitivity_control: SensitivityControl,
    /// The CSV file to write, if given.
    pub csv: Option<String>,
    /// The most points the sweep may have (`max_points`), if given.
    pub max_points: Option<usize>,
    /// The line of `max_points`, from 1 (0 when not given).
    pub max_points_line: usize,
    /// Whether to solve on the fast path (`fast`), if given.
    pub fast: Option<bool>,
    /// Derived model values (`[[derived]]`, T1551), in file order.
    pub derived: Vec<Derived>,
    /// T1905: the MIL-F-8785C flight phase category (`A`, `B` or `C`) and
    /// aircraft class (`I`, `IIL`, `IIC`, `III` or `IV`) for the
    /// [`LEVEL_COLUMNS`] (`[output]` `hq_category` and `hq_class`, given
    /// together), if given.
    pub hq: Option<(String, String)>,
    /// T1603: how the mode columns' system is built.
    pub mode_system: ModeSystem,
    /// T2764: the line of each of [`ModeSystem::lag_pairs`], from 1.
    pub lag_pair_lines: Vec<usize>,
    /// T2680: Korn's technology factor of the [`PAST_MCR`] column
    /// (`[output]` `kappa`), if given.
    pub kappa: Option<f64>,
    /// T2992: the section polars every point is solved with (`[sweep]`
    /// `polars`), if given.
    pub polars: Option<SweepPolars>,
}

/// T2992: the section polars of a sweep (`[sweep]` `polars`,
/// `karman_tsien` and `wave_drag`), as `volar trim --polars FILE
/// --karman-tsien --wave-drag KAPPA` takes them.
#[derive(Debug, Clone, PartialEq)]
pub struct SweepPolars {
    /// The side file that says which section reads which polar.
    pub file: String,
    /// The line of `polars`, from 1.
    pub line: usize,
    /// Whether the tables were measured at Mach 0 and are read with the
    /// Karman-Tsien rule (`karman_tsien`).
    pub karman_tsien: bool,
    /// Korn's technology factor of Lock's wave drag (`wave_drag`), if
    /// that drag is added.
    pub wave_drag: Option<f64>,
    /// T3674: whether the tables that end past stall are carried on to 90
    /// degrees for the [`STALL_COLUMNS`] (`extend_polars`), as `volar trim
    /// --decamber --extend-polars` has it.
    pub extend: bool,
    /// The line of `extend_polars`, from 1; 0 without it.
    pub extend_line: usize,
}

/// The `[output]` columns that hold a MIL-F-8785C level for `hq_category` and
/// `hq_class`, 1 to 4: the short period's (T1905), the Dutch roll's (T2733)
/// and the phugoid's, the roll mode's, the spiral's (T2750) and that of the last two
/// joined (T3162).
pub const LEVEL_COLUMNS: [&str; 6] = [
    "sp_level",
    "dutch_roll_level",
    "phugoid_level",
    "roll_level",
    "spiral_level",
    "roll_spiral_level",
];

/// Why a sweep with the level column `column` ([`LEVEL_COLUMNS`]) and
/// without `hq_category` and `hq_class` is refused.
#[must_use]
pub fn level_needs_hq(column: &str) -> String {
    format!(
        "mode column `{column}` needs [output] `hq_category` and `hq_class` (such as \"A\" and \"IIL\")"
    )
}

/// T2680: the `[output]` column that counts the strips past their critical
/// Mach number, as `volar grid --critical-mach` does.
pub const PAST_MCR: &str = "past_mcr";

/// T2828: the `[output]` columns that hold how far `CL` and `CDind` at the
/// file's vortex counts are from an endlessly fine mesh's, as
/// `volar solve --convergence` estimates it.
pub const MESH_ERRORS: [&str; 2] = ["CL_mesh_error", "CDind_mesh_error"];

/// T3667: the `[output]` columns of a sweep with section polars that say how
/// far the wing is from stall: the least stall margin of its strips (degrees,
/// negative past a section's largest lift) and how many strips are stalled, as
/// `volar solve --polars FILE --decamber` gives them for the point's state; and
/// (T3694) how many see an angle past their own polar's ends, where only
/// `extend_polars` has made it up.
pub const STALL_COLUMNS: [&str; 3] = ["stall_margin", "stalled_strips", "made_up_strips"];

/// T3667: why a sweep with the column `column` of [`STALL_COLUMNS`] and without
/// section polars is refused.
#[must_use]
pub fn stall_needs_polars(column: &str) -> String {
    format!("column `{column}` needs section polars ([sweep] `polars`)")
}

/// T3674: why a sweep with `extend_polars = true` and without one of the
/// [`STALL_COLUMNS`] is refused: its other columns read the tables as they are.
pub const EXTEND_NEEDS_STALL: &str = "`extend_polars` needs one of the [output] columns `stall_margin`, `stalled_strips` and `made_up_strips`";

impl SweepFile {
    /// Whether one of the [`STALL_COLUMNS`] is asked for.
    #[must_use]
    pub fn has_stall_column(&self) -> bool {
        (self.columns.iter()).any(|c| STALL_COLUMNS.contains(&c.as_str()))
    }

    /// The line (from 1) of an `extend_polars = true` that
    /// [`EXTEND_NEEDS_STALL`] refuses.
    #[must_use]
    pub fn idle_extend(&self) -> Option<usize> {
        let p = self.polars.as_ref().filter(|p| p.extend)?;
        (!self.has_stall_column()).then_some(p.extend_line)
    }
}

/// T3421: whether the `[output]` column `column`, no mode column, is one that
/// every point goes through AVL's trim loop for, as a mode column has it:
/// [`PAST_MCR`], [`MESH_ERRORS`], [`STALL_COLUMNS`], a [`whole_column`] and a
/// [`part_column`].
#[must_use]
pub fn exact_only(column: &str) -> bool {
    column == PAST_MCR
        || MESH_ERRORS.contains(&column)
        || STALL_COLUMNS.contains(&column)
        || whole_column(column).is_some()
        || part_column(column).is_some()
}

/// T3259, T3277, T3300, T3155: how the messages write the `[output]` columns that are
/// about one surface, body, control or derivative of the modes' system ([`part_column`]).
pub const PART_COLUMNS: &str = "downwash(SURFACE), shear(SURFACE), bending(SURFACE), CLa(SURFACE) to Cnr(SURFACE), CLd(CONTROL) to Cnd(CONTROL), per_g(CONTROL), margin(CX_u) to margin(Cn_r)";

/// T3155: the derivatives that `margin(DERIVATIVE)` takes, under the names of
/// `volar modes --margins`: each force and moment by the three velocities and
/// the three rates in body axes.
pub const MARGIN_DERIVATIVES: [&str; 36] = [
    "CX_u", "CX_v", "CX_w", "CX_p", "CX_q", "CX_r", "CY_u", "CY_v", "CY_w", "CY_p", "CY_q", "CY_r",
    "CZ_u", "CZ_v", "CZ_w", "CZ_p", "CZ_q", "CZ_r", "Cl_u", "Cl_v", "Cl_w", "Cl_p", "Cl_q", "Cl_r",
    "Cm_u", "Cm_v", "Cm_w", "Cm_p", "Cm_q", "Cm_r", "Cn_u", "Cn_v", "Cn_w", "Cn_p", "Cn_q", "Cn_r",
];

/// T3155: whether the `[output]` column `column` is a `margin(NAME)`, which
/// needs a mass file as a mode column does.
#[must_use]
pub fn is_margin(column: &str) -> bool {
    matches!(part_column(column), Some((PartValue::Margin, _)))
}

/// T3300: the derivatives by a control's deflection that `DERIVATIVE(CONTROL)`
/// asks for, as AVL's listing names them (`Cnd01`) but without the number.
pub const CONTROL_DERIVATIVES: [&str; 6] = ["CLd", "CYd", "CDd", "Cld", "Cmd", "Cnd"];

/// T3277: the derivatives that `DERIVATIVE(SURFACE)` takes a part of, under
/// AVL's names: each coefficient by alpha, beta and the three rates.
pub const PART_DERIVATIVES: [&str; 30] = [
    "CLa", "CLb", "CLp", "CLq", "CLr", "CYa", "CYb", "CYp", "CYq", "CYr", "CDa", "CDb", "CDp",
    "CDq", "CDr", "Cla", "Clb", "Clp", "Clq", "Clr", "Cma", "Cmb", "Cmp", "Cmq", "Cmr", "Cna",
    "Cnb", "Cnp", "Cnq", "Cnr",
];

/// T3280: those of [`PART_DERIVATIVES`] that are `[output]` columns for the
/// whole airplane without being among `volar_aero::sweep::DERIVATIVES`: they
/// stand with the columns about one surface and have no sensitivities.
pub const MORE_DERIVATIVES: [&str; 24] = [
    "CLb", "CLp", "CLq", "CLr", "CYa", "CYp", "CYq", "CYr", "CDa", "CDb", "CDp", "CDq", "CDr",
    "Cla", "Clb", "Clq", "Clr", "Cmb", "Cmp", "Cmr", "Cna", "Cnb", "Cnp", "Cnq",
];

/// T3312, T3944: the `[output]` columns of the balance in pitch, under the names
/// of `volar derivs --json` (the last two of its `--per-g`); they stand with
/// [`MORE_DERIVATIVES`].
pub const BALANCE_COLUMNS: [&str; 4] = [
    "neutral_point",
    "static_margin",
    "maneuver_point",
    "maneuver_margin",
];

/// T3944: whether the `[output]` column `column` is about a pull-up, which takes
/// the speed and the weight of the base run case
/// ([`SweepFile::pull_up_refusals`]).
#[must_use]
pub fn is_pull_up(column: &str) -> bool {
    use PartValue::{ManeuverMargin, ManeuverPoint, PerG};
    let value = whole_column(column).or_else(|| part_column(column).map(|(value, _)| value));
    matches!(value, Some(PerG | ManeuverPoint | ManeuverMargin))
}

/// T3941: whether the `[output]` column `column` holds an eigenmode or a number
/// of one (`volar_aero::sweep::MODE_COLUMNS`) or a [`is_margin`]: what takes the
/// speed, the mass and the inertias of the base run case
/// ([`SweepFile::mode_refusal`]).
#[must_use]
pub fn takes_modes(column: &str) -> bool {
    let modes = [
        "short_period",
        "phugoid",
        "dutch_roll",
        "roll",
        "spiral",
        "roll_spiral",
    ];
    let of_one = |(mode, _): (&str, &str)| modes.contains(&mode);
    column.split_once('.').is_some_and(of_one)
        || LEVEL_COLUMNS.contains(&column)
        || ["n_alpha", "cap"].contains(&column)
        || is_margin(column)
}

/// T3280, T3312: what one of [`MORE_DERIVATIVES`] or [`BALANCE_COLUMNS`]
/// holds of the whole airplane; `None` for every other column.
#[must_use]
pub fn whole_column(column: &str) -> Option<PartValue> {
    match column {
        "neutral_point" => Some(PartValue::NeutralPoint),
        "static_margin" => Some(PartValue::StaticMargin),
        "maneuver_point" => Some(PartValue::ManeuverPoint),
        "maneuver_margin" => Some(PartValue::ManeuverMargin),
        _ if MORE_DERIVATIVES.contains(&column) => {
            let at = PART_DERIVATIVES.iter().position(|d| *d == column);
            at.map(PartValue::Derivative)
        }
        _ => None,
    }
}

/// What a column of [`PART_COLUMNS`]'s kind holds of its surface, or a
/// [`whole_column`] of the airplane.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PartValue {
    /// The flow that the surface gets from the others and the bodies (T3259).
    Downwash,
    /// The largest shear along the surface's span (T3961).
    Shear,
    /// The largest bending moment along the surface's span (T3961).
    Bending,
    /// What the surface or body adds to this one of [`PART_DERIVATIVES`]
    /// (T3277), by its index.
    Derivative(usize),
    /// The airplane's derivative by the control's deflection (T3300): one of
    /// [`CONTROL_DERIVATIVES`], by its index.
    Control(usize),
    /// The x of the airplane's neutral point (T3312).
    NeutralPoint,
    /// How far the center of gravity is ahead of it, over `Cref` (T3312).
    StaticMargin,
    /// How many degrees the control turns for one g more in a pull-up (T3944).
    PerG,
    /// The x of the center of gravity at which a pull-up needs no deflection
    /// (T3944).
    ManeuverPoint,
    /// How far the center of gravity is ahead of it, over `Cref` (T3944).
    ManeuverMargin,
    /// How many times its value one of [`MARGIN_DERIVATIVES`] has left where a
    /// mode turns unstable as it shrinks (T3155).
    Margin,
}

/// T3259, T3277, T3300, T3155: what the `[output]` column `column` holds and of which
/// surface, body, control or derivative, when it is one of [`PART_COLUMNS`]'s kind: the downwash
/// and `Stab` for `downwash(Stab)`.
#[must_use]
pub fn part_column(column: &str) -> Option<(PartValue, &str)> {
    let (what, name) = column.strip_suffix(')')?.split_once('(')?;
    let at = |names: &[&str]| names.iter().position(|d| *d == what);
    let value = match what {
        "downwash" => PartValue::Downwash,
        "shear" => PartValue::Shear,
        "bending" => PartValue::Bending,
        "margin" => PartValue::Margin,
        "per_g" => PartValue::PerG,
        _ => (at(&PART_DERIVATIVES).map(PartValue::Derivative))
            .or_else(|| at(&CONTROL_DERIVATIVES).map(PartValue::Control))?,
    };
    (!name.is_empty()).then_some((value, name))
}

/// T3259, T3277: the [`PART_COLUMNS`] of the model `file`: each surface's
/// downwash, (T3961) then each one's largest shear and bending moment, then
/// each surface's and body's part of every derivative, then
/// (T3300) the derivatives by each control, (T3944) what each turns for one g
/// more and (T3155) the margins.
#[must_use]
pub fn part_columns(file: &crate::avl::AvlFile) -> Vec<String> {
    let surfaces = file.surfaces.iter().map(|s| s.name.trim());
    let bodies = file.bodies.iter().map(|b| b.name.trim());
    let downwash = surfaces.clone().map(|n| format!("downwash({n})"));
    let loads =
        (surfaces.clone()).flat_map(|n| ["shear", "bending"].map(|what| format!("{what}({n})")));
    let derivatives = (surfaces.chain(bodies))
        .flat_map(|n| PART_DERIVATIVES.iter().map(move |d| format!("{d}({n})")));
    let controls = file.control_names();
    let by_control = (controls.iter())
        .flat_map(|n| CONTROL_DERIVATIVES.iter().map(move |d| format!("{d}({n})")));
    let per_g = controls.iter().map(|n| format!("per_g({n})"));
    downwash
        .chain(loads)
        .chain(derivatives)
        .chain(by_control)
        .chain(per_g)
        .chain(MARGIN_DERIVATIVES.iter().map(|d| format!("margin({d})")))
        .filter(|c| part_column_error(file, c).is_none())
        .collect()
}

/// T3259, T3277: why the model `file` has no value for the column `column` of
/// [`PART_COLUMNS`]'s kind; `None` for one it has and for every other column.
#[must_use]
pub fn part_column_error(file: &crate::avl::AvlFile, column: &str) -> Option<String> {
    let (value, name) = part_column(column)?;
    let surfaces = file.surfaces.iter().map(|s| s.name.trim());
    let bodies = file.bodies.iter().map(|b| b.name.trim());
    let (names, kind, kinds): (Vec<&str>, _, _) = match value {
        PartValue::Downwash | PartValue::Shear | PartValue::Bending => {
            (surfaces.collect(), "surface", "surfaces")
        }
        PartValue::Derivative(_) => (
            surfaces.chain(bodies).collect(),
            "surface or body",
            "surfaces or bodies",
        ),
        PartValue::Control(_) | PartValue::PerG => (file.control_names(), "control", "controls"),
        PartValue::Margin => {
            let hint =
                (!MARGIN_DERIVATIVES.contains(&name)).then(|| name_hint(name, &MARGIN_DERIVATIVES));
            return hint.map(|hint| {
                format!(
                    "column `{column}`: no derivative is named `{name}` (there are CX, CY, CZ, Cl, Cm and Cn by u, v, w, p, q and r: CX_u to Cn_r){hint}"
                )
            });
        }
        // `part_column` gives none of them.
        PartValue::NeutralPoint
        | PartValue::StaticMargin
        | PartValue::ManeuverPoint
        | PartValue::ManeuverMargin => return None,
    };
    let why = match names.iter().filter(|n| **n == name).count() {
        0 => format!(
            "no {kind} is named `{name}` (the model has {}){}",
            if names.is_empty() {
                "none".to_owned()
            } else {
                names.join(", ")
            },
            name_hint(name, &names)
        ),
        1 if name.contains(',') => {
            "a name with a comma can't stand in the table's header".to_string()
        }
        1 if matches!(value, PartValue::Derivative(_))
            && (file.surfaces.iter()).any(|s| s.name.trim() == name && !s.load) =>
        {
            "`NOLOAD` leaves that surface out of the totals".to_string()
        }
        1 => return None,
        n => format!("{n} {kinds} are named `{name}`"),
    };
    Some(format!("column `{column}`: {why}"))
}

/// T1603: how a sweep's mode columns build each point's system
/// (`[output]` `approximate`, `rate_terms`, `lag` and `lag_pairs`), as `volar modes`'
/// options of those names; `None` is a key the file doesn't have.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ModeSystem {
    /// Etkin's approximate expressions (`--approximate`).
    pub approximate: Option<bool>,
    /// The alpha-dot and beta-dot terms (`--rate-terms`).
    pub rate_terms: Option<bool>,
    /// How the rate terms take the wake lag (`--lag`), one of
    /// [`LAG_AXES`]; only with `rate_terms = true`.
    pub lag: Option<String>,
    /// T2764: the (upstream, downstream) surface names that lag, whatever
    /// their `COMPONENT`s (`--lag-pairs`); only with `rate_terms = true`
    /// and without `lag`.
    pub lag_pairs: Vec<(String, String)>,
}

/// T1603: the values `[output]` `lag` takes, as `volar modes --lag` names them.
pub const LAG_AXES: [&str; 2] = ["x", "along"];

/// T2764: the surface names of a `lag_pairs` entry
/// (`UPSTREAM:DOWNSTREAM`, as `volar modes --lag-pairs` takes them), or
/// `None` when it isn't two names.
#[must_use]
pub fn parse_lag_pair(text: &str) -> Option<(String, String)> {
    let (a, b) = text.split_once(':')?;
    (!a.is_empty() && !b.is_empty() && !b.contains(':')).then(|| (a.to_string(), b.to_string()))
}

/// T2764: why the model `file` has no surfaces for the lag pair `pair`: the
/// first name of it that no surface has, its `YDUPLICATE` image included.
#[must_use]
pub fn lag_pair_error(file: &crate::avl::AvlFile, pair: &(String, String)) -> Option<String> {
    let has = |name: &str| {
        file.surfaces.iter().any(|s| {
            let own = s.name.trim_end_matches(' ');
            own == name || (s.y_duplicate.is_some() && format!("{own} (YDUP)") == name)
        })
    };
    let missing = [&pair.0, &pair.1].into_iter().find(|n| !has(n))?;
    let names: Vec<&str> = file.surfaces.iter().map(|s| s.name.trim()).collect();
    Some(format!(
        "lag pair `{}:{}`: no surface is named `{missing}` (the model has {}){}",
        pair.0,
        pair.1,
        names.join(", "),
        name_hint(missing, &names)
    ))
}

/// T1905: the categories `[output]` `hq_category` takes, as `volar modes --levels` names them.
pub const HQ_CATEGORIES: [&str; 3] = ["A", "B", "C"];
/// T1905: the classes `[output]` `hq_class` takes, as `volar modes --levels` names them.
pub const HQ_CLASSES: [&str; 5] = ["I", "IIL", "IIC", "III", "IV"];

/// A derived model value (T1551, plan B4c): a model path set at each
/// point from an expression of the sweep's parameters, after the
/// parameters are set.
#[derive(Debug, Clone, PartialEq)]
pub struct Derived {
    /// The model path it sets.
    pub path: String,
    /// The expression as written.
    pub text: String,
    /// The parsed expression.
    pub expr: Expr,
    /// The line of its `[[derived]]` header, from 1.
    pub line: usize,
}

/// An arithmetic expression of a [`Derived`] value: numbers, the sweep's
/// parameters (by index), `+ - * /`, unary minus and parentheses.
#[derive(Debug, Clone, PartialEq)]
pub enum Expr {
    /// A number.
    Number(f64),
    /// The value of parameter `k` (from 0, file order) at the point.
    Parameter(usize),
    /// `-x`.
    Neg(Box<Expr>),
    /// `a op b` with `op` one of `+ - * /`.
    Binary(char, Box<Expr>, Box<Expr>),
}

impl Expr {
    /// The value at a point whose parameters have the values `params`.
    ///
    /// # Errors
    /// `"division by zero"` when a divisor is zero.
    pub fn eval(&self, params: &[f64]) -> Result<f64, &'static str> {
        Ok(match self {
            Self::Number(x) => *x,
            Self::Parameter(k) => params[*k],
            Self::Neg(a) => -a.eval(params)?,
            Self::Binary(op, a, b) => {
                let (a, b) = (a.eval(params)?, b.eval(params)?);
                match op {
                    '+' => a + b,
                    '-' => a - b,
                    '*' => a * b,
                    _ => {
                        if b == 0.0 {
                            return Err("division by zero");
                        }
                        a / b
                    }
                }
            }
        })
    }

    /// Parses `text` with the parameter paths `params` (a path is matched
    /// as written, the longest first).
    ///
    /// # Errors
    /// The reason, with the 1-based character column where it was found.
    pub fn parse(text: &str, params: &[&str]) -> Result<Self, String> {
        let chars: Vec<char> = text.chars().collect();
        let mut order: Vec<usize> = (0..params.len()).collect();
        order.sort_by_key(|&k| std::cmp::Reverse(params[k].chars().count()));
        let mut p = ExprParser {
            chars: &chars,
            at: 0,
            params,
            order,
        };
        let e = p.sum()?;
        p.skip();
        if p.at < chars.len() {
            return Err(format!(
                "unexpected `{}` at column {}",
                chars[p.at],
                p.at + 1
            ));
        }
        Ok(e)
    }
}

/// Where the expression `text` names a parameter of `params` a letter or two
/// off, for an editor to put it right (T2930): the characters from the first
/// to past the last of the wrong name (from 0), and the path that
/// [`Expr::parse`]'s refusal says was meant.
#[must_use]
pub fn expr_meant(text: &str, params: &[&str]) -> Option<(std::ops::Range<usize>, String)> {
    let message = Expr::parse(text, params).err()?;
    let (_, after) = message.split_once("` at column ")?;
    let (column, _) = after.split_once(" starts no number")?;
    let at = column.parse::<usize>().ok()? - 1;
    let chars: Vec<char> = text.chars().collect();
    let (len, path) = path_meant(&chars[at..], params)?;
    Some((at..at + len, path))
}

struct ExprParser<'a> {
    chars: &'a [char],
    at: usize,
    params: &'a [&'a str],
    order: Vec<usize>,
}

impl ExprParser<'_> {
    fn skip(&mut self) {
        while self.at < self.chars.len() && self.chars[self.at].is_whitespace() {
            self.at += 1;
        }
    }

    fn peek(&mut self) -> Option<char> {
        self.skip();
        self.chars.get(self.at).copied()
    }

    fn sum(&mut self) -> Result<Expr, String> {
        let mut e = self.product()?;
        while let Some(op @ ('+' | '-')) = self.peek() {
            self.at += 1;
            e = Expr::Binary(op, Box::new(e), Box::new(self.product()?));
        }
        Ok(e)
    }

    fn product(&mut self) -> Result<Expr, String> {
        let mut e = self.factor()?;
        while let Some(op @ ('*' | '/')) = self.peek() {
            self.at += 1;
            e = Expr::Binary(op, Box::new(e), Box::new(self.factor()?));
        }
        Ok(e)
    }

    fn factor(&mut self) -> Result<Expr, String> {
        let Some(c) = self.peek() else {
            return Err(format!("expression ends early at column {}", self.at + 1));
        };
        if c == '-' {
            self.at += 1;
            return Ok(Expr::Neg(Box::new(self.factor()?)));
        }
        if c == '(' {
            let open = self.at;
            self.at += 1;
            let e = self.sum()?;
            if self.peek() != Some(')') {
                return Err(format!("`(` at column {} is not closed", open + 1));
            }
            self.at += 1;
            return Ok(e);
        }
        if c.is_ascii_digit() || c == '.' {
            let start = self.at;
            let mut end = start;
            while end < self.chars.len() {
                let d = self.chars[end];
                let exp_sign = (d == '+' || d == '-')
                    && end > start
                    && matches!(self.chars[end - 1], 'e' | 'E');
                if d.is_ascii_digit() || d == '.' || d == 'e' || d == 'E' || exp_sign {
                    end += 1;
                } else {
                    break;
                }
            }
            let word: String = self.chars[start..end].iter().collect();
            return match word.parse::<f64>() {
                Ok(x) if x.is_finite() => {
                    self.at = end;
                    Ok(Expr::Number(x))
                }
                _ => Err(format!("bad number `{word}` at column {}", start + 1)),
            };
        }
        for &k in &self.order {
            let path: Vec<char> = self.params[k].chars().collect();
            if self.chars[self.at..].starts_with(&path) {
                self.at += path.len();
                return Ok(Expr::Parameter(k));
            }
        }
        let meant = path_meant(&self.chars[self.at..], self.params).map(|(_, path)| path);
        Err(format!(
            "`{c}` at column {} starts no number, parameter path or `(`{}",
            self.at + 1,
            crate::avl::bind::meant(meant)
        ))
    }
}

/// The parameter path of `params` that the start of `rest` is in another
/// case or a letter or two off, after the characters it stands for (T2930);
/// none for a name that sweeps can know by itself but this one doesn't sweep
/// (`Bref` beside `Sref`), nor for a path with other numbers in it
/// (`WING.section1.chord` beside `WING.section2.chord`).
fn path_meant(rest: &[char], params: &[&str]) -> Option<(usize, String)> {
    let ends = (1..=rest.len()).filter(|&n| {
        rest.get(n)
            .is_none_or(|c| c.is_whitespace() || "+-*/()".contains(*c))
    });
    let words: Vec<String> = ends.map(|n| rest[..n].iter().collect()).collect();
    let known = |w: &str| RUN_CASE_NAMES.contains(&w) || crate::avl::bind::HEADER_KEYS.contains(&w);
    if words.first().is_none_or(|w| known(w)) {
        return None;
    }
    let digits = |s: &str| -> String { s.chars().filter(char::is_ascii_digit).collect() };
    let pairs = words.iter().flat_map(|w| {
        (params.iter().copied())
            .filter(|p| digits(p) == digits(w))
            .map(move |p| (w.as_str(), p))
    });
    let (word, path) = crate::avl::bind::name_meant(pairs)?;
    Some((word.chars().count(), path))
}

/// How a sweep combines its parameters' values.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sampling {
    /// Every combination (the default).
    Factorial,
    /// The k-th values of all parameters together (equal counts).
    Zip,
    /// A Latin hypercube over each parameter's `start`..`stop`.
    Lhs {
        /// Number of samples.
        samples: usize,
        /// Random seed.
        seed: u64,
    },
}

/// One swept parameter.
#[derive(Debug, Clone, PartialEq)]
pub struct Parameter {
    /// What it sets (a run-case variable or a model path, bound in T796).
    pub path: String,
    /// Its values.
    pub values: Values,
    /// The line of its `[[parameter]]` header, from 1.
    pub line: usize,
}

/// The tables a sweep file may hold (T2295), as the parser lists them.
pub const TABLES: [&str; 4] = ["sweep", "parameter", "output", "derived"];

/// The keys a `[sweep]` table may hold (T2287), in the parser's order.
pub const SWEEP_KEYS: [&str; 14] = [
    "model",
    "mass",
    "run",
    "case",
    "load_factor",
    "sampling",
    "samples",
    "seed",
    "max_points",
    "fast",
    "polars",
    "karman_tsien",
    "wave_drag",
    "extend_polars",
];

/// The keys a `[[parameter]]` table may hold (T2287).
pub const PARAMETER_KEYS: [&str; 6] = ["path", "values", "start", "stop", "count", "step"];

/// The keys a `[[derived]]` table may hold (T2287).
pub const DERIVED_KEYS: [&str; 2] = ["path", "expr"];

/// How the sensitivity columns choose their steps (`[output]`, T1559).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct SensitivityControl {
    /// The step of each sensitivity path (`sensitivity_steps`; empty when
    /// not given: the default step); with `tol` the step to start from.
    pub steps: Vec<f64>,
    /// `sensitivity_tol`: halve the steps until every error bound is
    /// within this fraction of its output, and add a column with the
    /// largest one per path, if given.
    pub tol: Option<f64>,
}

/// The keys the `[output]` table may hold (T2287).
pub const OUTPUT_KEYS: [&str; 12] = [
    "columns",
    "csv",
    "sensitivities",
    "sensitivity_steps",
    "sensitivity_tol",
    "hq_category",
    "hq_class",
    "approximate",
    "rate_terms",
    "lag",
    "lag_pairs",
    "kappa",
];

/// A parameter's values.
#[derive(Debug, Clone, PartialEq)]
pub enum Values {
    /// An explicit list.
    List(Vec<f64>),
    /// `count` evenly spaced values from `start` to `stop`, both included.
    Count {
        /// First value.
        start: f64,
        /// Last value.
        stop: f64,
        /// Number of values, at least 2.
        count: usize,
    },
    /// From `start` by `step` while not past `stop`.
    Step {
        /// First value.
        start: f64,
        /// Bound (included when reached).
        stop: f64,
        /// Increment, nonzero, of the sign of `stop - start`.
        step: f64,
    },
    /// The bounds of a Latin-hypercube parameter.
    Bounds {
        /// Lower end.
        start: f64,
        /// Upper end.
        stop: f64,
    },
}

/// Why [`parse_sweep`] refused a file: the line (from 1) and what was
/// wrong there.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SweepError {
    /// The line, from 1.
    pub line: usize,
    /// What was wrong.
    pub message: String,
}

impl std::fmt::Display for SweepError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "line {}: {}", self.line, self.message)
    }
}

impl std::error::Error for SweepError {}

type Item<'i> = (
    &'i Spanned<std::borrow::Cow<'i, str>>,
    &'i Spanned<DeValue<'i>>,
);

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

    fn err<T>(&self, offset: usize, message: impl Into<String>) -> Result<T, SweepError> {
        Err(SweepError {
            line: self.line(offset),
            message: message.into(),
        })
    }

    /// The keys of a table in file order, unknown keys refused.
    fn items<'i>(
        &self,
        table: &'i DeTable<'i>,
        name: &str,
        known: &[&str],
    ) -> Result<Vec<Item<'i>>, SweepError> {
        let mut items: Vec<Item<'i>> = table.iter().collect();
        items.sort_by_key(|(k, _)| k.span().start);
        for (k, _) in &items {
            if !known.contains(&k.get_ref().as_ref()) {
                return self.err(
                    k.span().start,
                    format!("unknown key `{}` in {name}", k.get_ref()),
                );
            }
        }
        Ok(items)
    }

    fn string(&self, key: &str, v: &Spanned<DeValue<'_>>) -> Result<String, SweepError> {
        match v.get_ref() {
            DeValue::String(s) if !s.is_empty() => Ok(s.to_string()),
            _ => self.err(
                v.span().start,
                format!("`{key}` must be a non-empty string"),
            ),
        }
    }

    fn integer(&self, key: &str, v: &Spanned<DeValue<'_>>, min: i64) -> Result<i64, SweepError> {
        let what = if min > 0 {
            "a positive integer"
        } else {
            "an integer of at least 0"
        };
        match v.get_ref() {
            DeValue::Integer(i) => {
                let digits = i.as_str().replace('_', "");
                match i64::from_str_radix(&digits, i.radix()) {
                    Ok(n) if n >= min => Ok(n),
                    _ => self.err(v.span().start, format!("`{key}` must be {what}")),
                }
            }
            _ => self.err(v.span().start, format!("`{key}` must be {what}")),
        }
    }

    fn number(&self, key: &str, v: &Spanned<DeValue<'_>>) -> Result<f64, SweepError> {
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
}

/// Reads a sweep file.
///
/// # Errors
/// [`SweepError`]: TOML syntax errors (the parser's message), unknown
/// tables or keys, missing or ill-typed values, and inconsistent
/// parameters, each with its line.
pub fn parse_sweep(text: &str) -> Result<SweepFile, SweepError> {
    parse(text, None)
}

/// [`parse_sweep`] of the sweep file `text` in the folder `dir`. When a
/// `[[derived]]` expression is refused for a name that the model knows, and
/// the parameter it is a letter or two off is not in the model, the
/// parameter is the wrong one and its refusal is given (T2947).
///
/// # Errors
/// As [`parse_sweep`].
pub fn parse_sweep_beside(text: &str, dir: &std::path::Path) -> Result<SweepFile, SweepError> {
    parse(text, None).map_err(|e| wrong_parameter(text, dir).map_or(e, |w| w.error))
}

/// A swept parameter that is not in the model, though an expression names
/// the one that was meant ([`wrong_parameter`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WrongParameter {
    /// The parameter's path as written.
    pub path: String,
    /// The model's path or name that the expression has.
    pub meant: String,
    /// The refusal, at the parameter's table.
    pub error: SweepError,
}

/// The parameter of the sweep file `text` in the folder `dir` that is to
/// blame for the refusal of its first refused expression (T2947); none when
/// the model can't be read, does not know the expression's name or knows the
/// parameter's.
#[must_use]
pub fn wrong_parameter(text: &str, dir: &std::path::Path) -> Option<WrongParameter> {
    let mut faults = Faults::default();
    let file = parse(text, Some(&mut faults)).ok()?;
    // The first refusal of all, or the strict reading stops before it.
    let expression = faults.list.first()?.expression.as_deref()?;
    let names: Vec<&str> = faults.names.iter().map(String::as_str).collect();
    read_beside(&file, dir)?.wrong_parameter(expression, &names, &file.parameters)
}

/// Every parameter and `[[derived]]` table of the sweep file `text` that is
/// refused, each at its line (T3078): what [`parse_sweep_beside`] (with the
/// file's folder `dir`; without it [`parse_sweep`]) refuses the file with
/// first, then the others from the top. With `dir` those whose names the model
/// beside the file does not know are among them, those that would change
/// nothing beside its run case ([`SweepFile::held_refusals`]) and, of both
/// kinds, the `[output]` sensitivities, `lag_pairs` (T3251) and `downwash(...)`
/// `Cma(...)` and `Cnd(...)` columns (T3259, T3277, T3300) and the columns about
/// a pull-up or the modes ([`SweepFile::case_refusals`]). An expression with the name
/// of a parameter that is itself refused is not told for that. Empty for a
/// file without any; a file that can't be read as a sweep at all has that one
/// refusal.
#[must_use]
pub fn sweep_refusals(text: &str, dir: Option<&std::path::Path>) -> Vec<SweepError> {
    let mut faults = Faults::default();
    let file = match parse(text, Some(&mut faults)) {
        Ok(f) => f,
        Err(e) => return vec![e],
    };
    let names: Vec<&str> = faults.names.iter().map(String::as_str).collect();
    let beside = dir.and_then(|d| read_beside(&file, d));
    let mut all: Vec<SweepError> = Vec::new();
    for fault in &faults.list {
        let wrong = fault.expression.as_ref().and_then(|e| {
            (beside.as_ref()).and_then(|b| b.wrong_parameter(e, &names, &file.parameters))
        });
        all.push(wrong.map_or_else(|| fault.error.clone(), |w| w.error));
    }
    if let Some(b) = &beside {
        all.extend(b.unknown_names(&file));
    }
    all.extend(dir.map_or(Vec::new(), |d| held_beside(&file, d)));
    // The first stays the first: it is what the commands stop with.
    let first = usize::from(!faults.list.is_empty());
    all[first..].sort_by_key(|e| e.line);
    let mut told: Vec<SweepError> = Vec::with_capacity(all.len());
    for e in all {
        if !told.contains(&e) {
            told.push(e);
        }
    }
    told
}

/// The sweep file `text` without its refused `[[parameter]]` and
/// `[[derived]]` tables and what is past a fault in `[output]`, for an editor
/// that goes on with the rest (T3082); none when it isn't a sweep file at all.
#[must_use]
pub fn readable_tables(text: &str) -> Option<SweepFile> {
    parse(text, Some(&mut Faults::default())).ok()
}

/// The refusals that [`parse`] goes on after.
#[derive(Default)]
struct Faults {
    /// In the order of the strict reading.
    list: Vec<Fault>,
    /// The paths of every `[[parameter]]` table, the refused ones too.
    names: Vec<String>,
    /// Whether a refused `[[parameter]]` table has no path that can be read.
    unnamed: bool,
}

impl Faults {
    fn tell(&mut self, error: SweepError) {
        self.list.push(Fault {
            error,
            expression: None,
        });
    }
}

/// The `path` of a `[[parameter]]` table, when it is one that can be read.
fn path_of(table: &Spanned<DeValue<'_>>) -> Option<String> {
    let DeValue::Table(t) = table.get_ref() else {
        return None;
    };
    let (_, path) = t.iter().find(|(k, _)| k.get_ref() == "path")?;
    match path.get_ref() {
        DeValue::String(s) if !s.is_empty() => Some(s.to_string()),
        _ => None,
    }
}

/// One of them.
struct Fault {
    error: SweepError,
    /// The `expr` that can't be read, when that is the fault.
    expression: Option<String>,
}

impl SweepFile {
    /// T3609: whether `fast` reaches this sweep's [`MESH_ERRORS`] columns: a
    /// parameter or a `[[derived]]` path moves the model's geometry, and the
    /// doubled mesh of one shape then takes its solutions from the factors of
    /// the last one's. (A header key, such as `Sref`, moves no vortex.)
    #[must_use]
    pub fn fast_mesh_errors(&self) -> bool {
        let moves = |path: &str| path.contains('.') && crate::avl::is_model_path(path);
        self.columns
            .iter()
            .any(|c| MESH_ERRORS.contains(&c.as_str()))
            && (self.parameters.iter().any(|p| moves(&p.path))
                || self.derived.iter().any(|d| moves(&d.path)))
    }

    /// The paths of this sweep, over the base run case of `case`, that would
    /// change nothing beside the run case's own values (T3242, T3244), each at
    /// its line and in the order the commands refuse them: the sensitivities
    /// ([`held_sensitivity`]), the parameters and the `[[derived]]` paths
    /// ([`held_refusal`]). None without a run file, or when it lacks the run
    /// case, which has an error of its own.
    #[must_use]
    pub fn held_refusals(&self, case: &crate::case::Case) -> Vec<SweepError> {
        let ir = self.case.unwrap_or(1);
        let crate::case::RunFile::Read { tables, .. } = &case.run else {
            return Vec::new();
        };
        if ir > tables.nrun {
            return Vec::new();
        }
        let run = &case.run_path;
        let named = [case.avl.control_names(), case.avl.design_names()].concat();
        let slopes = (self.sensitivities.iter())
            .zip(&self.sensitivity_lines)
            .filter_map(|(path, &line)| Some((line, held_sensitivity(path, ir, run)?)));
        let parameters = self.parameters.iter().map(|p| (&p.path, p.line));
        let derived = self.derived.iter().map(|d| (&d.path, d.line));
        let swept = parameters
            .chain(derived)
            .filter(|(path, _)| !named.contains(&path.as_str()))
            .filter_map(|(path, line)| Some((line, held_refusal(path, ir, run)?)));
        slopes
            .chain(swept)
            .map(|(line, message)| SweepError { line, message })
            .collect()
    }

    /// The model in the folder `dir` of this sweep file, with the run and mass
    /// files that it names or the model's own, when the model reads.
    #[must_use]
    pub fn case_beside(&self, dir: &std::path::Path) -> Option<crate::case::Case> {
        let model = dir.join(&self.model);
        let beside = |named: &Option<String>, kind: &str| match named {
            Some(name) => dir.join(name),
            None => crate::case::companion_path(&model, kind),
        };
        let (mass, run) = (beside(&self.mass, "mass"), beside(&self.run, "run"));
        crate::case::load_with(&model, &mass, &run).ok()
    }

    /// The pull-up of the base run case of `case` (T3944); none without a run
    /// file, or when it lacks the run case.
    #[must_use]
    pub fn pull_up(&self, case: &crate::case::Case) -> Option<PullUp> {
        let ir = self.case.unwrap_or(1);
        let crate::case::RunFile::Read { tables, .. } = &case.run else {
            return None;
        };
        let mass = crate::run::mass::MassValues::from_file(case.mass.as_ref());
        (ir <= tables.nrun).then(|| PullUp::of(tables, ir, &mass))
    }

    /// Why every point can't be flown at the `load_factor` (T3959): the base run
    /// case of `case` has no speed or no weight, a path or a sensitivity is of
    /// what the load factor sets, or a column takes the modes, which are those
    /// of a steady flight. None without a `load_factor`, or when the run file
    /// lacks the run case, which has an error of its own.
    #[must_use]
    pub fn load_factor_refusals(&self, case: &crate::case::Case) -> Vec<SweepError> {
        let Some(n) = self.load_factor else {
            return Vec::new();
        };
        let run = case.run_path.display();
        let ir = self.case.unwrap_or(1);
        let lacks = match &case.run {
            crate::case::RunFile::Read { tables, .. } if ir > tables.nrun => return Vec::new(),
            crate::case::RunFile::Read { .. } => (self.pull_up(case))
                .and_then(|p| p.lacks())
                .map(|what| format!("run case {ir} of {run} has no {what} above zero")),
            _ => Some(format!(
                "it takes the speed and the weight of a run case of a .run file, and {} has none ({run} can't be read)",
                self.model
            )),
        };
        let lacks = lacks.map(|why| SweepError {
            line: self.load_factor_line,
            message: format!("`load_factor`: {why}"),
        });
        // A control or design variable of the same name comes before a target.
        let named = [case.avl.control_names(), case.avl.design_names()].concat();
        let parameters = self.parameters.iter().filter_map(|p| {
            let message = self.load_factor_sets(&p.path)?;
            let line = p.line;
            (p.path != "CL" || !named.contains(&"CL")).then_some(SweepError { line, message })
        });
        let slopes = (self.sensitivities.iter())
            .zip(&self.sensitivity_lines)
            .filter_map(|(path, &line)| {
                let message = self.load_factor_holds(path)?;
                Some(SweepError { line, message })
            });
        let modes = (self.columns.iter().zip(&self.column_lines))
            .filter(|(c, _)| takes_modes(c))
            .map(|(c, &line)| SweepError {
                line,
                message: format!(
                    "mode column `{c}`: the modes are those of a steady flight, not of a pull-up at load_factor = {n}"
                ),
            });
        lacks
            .into_iter()
            .chain(parameters)
            .chain(slopes)
            .chain(modes)
            .collect()
    }

    /// Why a sweep with a `load_factor` refuses the parameter `path` (T3959), which
    /// that sets at every point. (A control or design variable named `CL` is not
    /// the trim target, which the caller looks at.)
    #[must_use]
    pub fn load_factor_sets(&self, path: &str) -> Option<String> {
        let n = self.load_factor?;
        let sets = match path {
            "alpha" => "trims the angle of attack to",
            "qc2V" => "gives the pitch rate of",
            "CL" => "gives the lift coefficient of",
            _ => return None,
        };
        Some(format!(
            "`{path}`: load_factor = {n} {sets} every point; leave one out"
        ))
    }

    /// Whether the sweep sets by `path` the variable `variable` that its base run
    /// case trims ([`sets_variable`]), which drops that trim. At a `load_factor`
    /// (T3959) the run case's own trims of alpha and the rates are gone already.
    #[must_use]
    pub fn drops_trim(&self, path: &str, variable: &str) -> bool {
        let flown = ["alpha", "pb2V", "qc2V", "rb2V"].contains(&path);
        !(flown && self.load_factor.is_some()) && sets_variable(path, variable)
    }

    /// Why a sweep with a `load_factor` has no sensitivity to the header value
    /// `path` (T3959): the lift coefficient or the pitch rate of a point comes
    /// from it, which a sensitivity holds.
    #[must_use]
    pub fn load_factor_holds(&self, path: &str) -> Option<String> {
        let n = self.load_factor?;
        let what = match path {
            "Sref" => "lift coefficient",
            "Cref" => "pitch rate",
            _ => return None,
        };
        Some(format!(
            "no sensitivity to `{path}`: the {what} at load_factor = {n} comes from it, and a \
             sensitivity holds that; leave it out"
        ))
    }

    /// The columns of this sweep about a pull-up ([`is_pull_up`]), each at its
    /// line, when the base run case of `case` has no speed or no weight (T3944).
    /// None when the run file lacks the run case, which has an error of its own.
    #[must_use]
    pub fn pull_up_refusals(&self, case: &crate::case::Case) -> Vec<SweepError> {
        let run = case.run_path.display();
        let why = match &case.run {
            crate::case::RunFile::Read { .. } => {
                let Some(what) = self.pull_up(case).and_then(|p| p.lacks()) else {
                    return Vec::new();
                };
                let ir = self.case.unwrap_or(1);
                format!(": run case {ir} of {run} has no {what} above zero")
            }
            _ => format!(
                " takes the speed and the weight of a run case of a .run file, and {} has none ({run} can't be read)",
                self.model
            ),
        };
        let unnamed = |c: &String| part_column_error(&case.avl, c).is_some();
        (self.columns.iter().zip(&self.column_lines))
            .filter(|(c, _)| is_pull_up(c) && !unnamed(c))
            .map(|(c, &line)| SweepError {
                line,
                message: format!("column `{c}`{why}"),
            })
            .collect()
    }

    /// The first column of this sweep that takes the modes ([`takes_modes`]), at
    /// its line, when the base run case of `case` has no speed, mass or inertia,
    /// or there is no run file (T3941): no path of a sweep sets one of them, so
    /// every point would fail. Those that the mass file has are named, since AVL
    /// takes them from it only at `MSET`. None without a mass file, or when the
    /// run file lacks the run case: errors of their own.
    #[must_use]
    pub fn mode_refusal(&self, case: &crate::case::Case) -> Option<SweepError> {
        use crate::run::tables::Parameter::{self, Ixx, Iyy, Izz, Mass, Velocity};
        let mass = case.mass.as_ref()?;
        let at = self.columns.iter().position(|c| takes_modes(c))?;
        let run = case.run_path.display();
        let named = |all: &mut dyn Iterator<Item = Parameter>| {
            let name = |p: Parameter| String::from_utf8_lossy(&p.name()).trim_end().to_string();
            crate::run::read::listed(all.map(name))
        };
        let why = match &case.run {
            crate::case::RunFile::Read { tables, .. } => {
                let ir = self.case.unwrap_or(1);
                let values = tables.parval.get(ir.checked_sub(1)?)?;
                let needed = [Velocity, Mass, Ixx, Iyy, Izz].into_iter();
                let lacks: Vec<Parameter> = needed.filter(|p| values[*p as usize] <= 0.0).collect();
                if ir > tables.nrun || lacks.is_empty() {
                    return None;
                }
                let given = crate::run::mass::given_by(mass, &lacks);
                let given = given.iter().filter(|(_, v)| *v > 0.0).map(|(p, _)| *p);
                let there = match named(&mut given.into_iter()) {
                    none if none.is_empty() => none,
                    names => format!(
                        "; {} gives {names}, which AVL's `MSET 0` writes into the run cases",
                        case.mass_path.display()
                    ),
                };
                format!(
                    ": run case {ir} of {run} has no {} above zero{there}",
                    named(&mut lacks.into_iter())
                )
            }
            _ => format!(
                " takes the speed, the mass and the inertias of a run case of a .run file, and {} \
                 has none ({run} can't be read)",
                self.model
            ),
        };
        Some(SweepError {
            line: self.column_lines[at],
            message: format!("mode column `{}`{why}", self.columns[at]),
        })
    }

    /// Why the base run case of `case` can't give what the columns ask for:
    /// [`Self::load_factor_refusals`], [`Self::pull_up_refusals`], then
    /// [`Self::mode_refusal`].
    #[must_use]
    pub fn case_refusals(&self, case: &crate::case::Case) -> Vec<SweepError> {
        let mut all = self.load_factor_refusals(case);
        all.extend(self.pull_up_refusals(case));
        all.extend(self.mode_refusal(case));
        all
    }

    /// Whether a column takes more of the base run case than its state and
    /// controls, as [`Self::case_refusals`] asks.
    #[must_use]
    pub fn asks_of_the_case(&self) -> bool {
        self.load_factor.is_some() || (self.columns.iter()).any(|c| is_pull_up(c) || takes_modes(c))
    }
}

/// The model beside a sweep file.
struct Beside(crate::avl::AvlFile);

/// [`SweepFile::held_refusals`] and [`SweepFile::case_refusals`] of the sweep
/// file `file` in the folder `dir`.
fn held_beside(file: &SweepFile, dir: &std::path::Path) -> Vec<SweepError> {
    file.case_beside(dir).map_or(Vec::new(), |case| {
        [file.held_refusals(&case), file.case_refusals(&case)].concat()
    })
}

/// The model that the sweep file `file` in the folder `dir` names, when it
/// reads.
fn read_beside(file: &SweepFile, dir: &std::path::Path) -> Option<Beside> {
    let bytes = std::fs::read(dir.join(&file.model)).ok()?;
    let avl = crate::avl::parse_avl(&crate::text::decode(&bytes).text).ok()?;
    Some(Beside(avl))
}

impl Beside {
    /// Whether `name` is a run-case variable, a control or a design variable.
    fn sets_the_case(&self, name: &str) -> bool {
        RUN_CASE_NAMES.contains(&name)
            || self.0.control_names().contains(&name)
            || self.0.design_names().contains(&name)
    }

    /// Why the model has nothing called `name` to sweep, or none.
    fn unknown(&self, name: &str) -> Option<String> {
        if self.sets_the_case(name) || TARGET_NAMES.iter().any(|(n, _)| *n == name) {
            return None;
        }
        if crate::avl::is_model_path(name) {
            return crate::avl::model_value(&self.0, name).err();
        }
        let (controls, designs) = (self.0.control_names(), self.0.design_names());
        Some(unknown_parameter(name, &controls, &designs))
    }

    /// The parameters and derived paths of `file` that name nothing that can
    /// be set, its sensitivities to nothing and its `lag_pairs` with a surface
    /// or a `downwash(...)` or `Cma(...)` column with a surface that is not
    /// there (T3251, T3259, T3277), as `volar sweep` refuses them.
    fn unknown_names(&self, file: &SweepFile) -> Vec<SweepError> {
        let parameters = file.parameters.iter().filter_map(|p| {
            let message = self.unknown(&p.path)?;
            Some(SweepError {
                line: p.line,
                message,
            })
        });
        let derived = file.derived.iter().filter_map(|d| {
            let message = if self.sets_the_case(&d.path) {
                derived_case_name(&d.path)
            } else {
                crate::avl::model_value(&self.0, &d.path).err()?
            };
            Some(SweepError {
                line: d.line,
                message,
            })
        });
        let sensitivities = (file.sensitivities.iter())
            .zip(&file.sensitivity_lines)
            .filter_map(|(path, &line)| {
                let message = crate::avl::model_value(&self.0, path).err()?;
                Some(SweepError { line, message })
            });
        let pairs = (file.mode_system.lag_pairs.iter())
            .zip(&file.lag_pair_lines)
            .filter_map(|(pair, &line)| {
                let message = lag_pair_error(&self.0, pair)?;
                Some(SweepError { line, message })
            });
        // T3259.
        let columns = (file.columns.iter())
            .zip(&file.column_lines)
            .filter_map(|(c, &line)| {
                let message = part_column_error(&self.0, c)?;
                Some(SweepError { line, message })
            });
        (parameters.chain(derived))
            .chain(sensitivities)
            .chain(pairs)
            .chain(columns)
            .collect()
    }

    /// [`wrong_parameter`] of the refused `expression`, with the paths `names`
    /// of the parameters.
    fn wrong_parameter(
        &self,
        expression: &str,
        names: &[&str],
        parameters: &[Parameter],
    ) -> Option<WrongParameter> {
        let named = expr_meant(expression, names).map(|(span, path)| {
            let word: String = (expression.chars().skip(span.start))
                .take(span.len())
                .collect();
            (word, path)
        });
        // A name every model has (`Cref`) has no parameter of its own in the
        // expression's refusal: the one whose place it takes.
        let (controls, designs) = (self.0.control_names(), self.0.design_names());
        let (word, path) = named.or_else(|| {
            parameters.iter().find_map(|p| {
                let word = parameter_meant(&p.path, &controls, &designs)?;
                let put = |n: &&str| {
                    if *n == p.path {
                        word.clone()
                    } else {
                        (*n).to_string()
                    }
                };
                let names: Vec<String> = names.iter().map(put).collect();
                let names: Vec<&str> = names.iter().map(String::as_str).collect();
                Expr::parse(expression, &names)
                    .is_ok()
                    .then(|| (word.clone(), p.path.clone()))
            })
        })?;
        if self.unknown(&word).is_some() {
            return None;
        }
        let message = self.unknown(&path)?;
        let line = parameters.iter().find(|p| p.path == path)?.line;
        Some(WrongParameter {
            path,
            meant: word,
            error: SweepError { line, message },
        })
    }
}

/// The refusal of a `[[derived]]` path that is a name of the run case.
#[must_use]
pub fn derived_case_name(path: &str) -> String {
    format!(
        "derived path `{path}` must be a model value, not a run-case, control or design variable"
    )
}

/// [`parse_sweep`]; with `faults` a refused `[[parameter]]` or `[[derived]]`
/// table, unequal counts and a refused `[output]` go there instead of ending
/// the reading.
fn parse(text: &str, mut faults: Option<&mut Faults>) -> Result<SweepFile, SweepError> {
    let cx = Ctx { text };
    let doc = DeTable::parse(text).map_err(|e| SweepError {
        line: cx.line(e.span().map_or(0, |s| s.start)),
        message: e.message().to_string(),
    })?;
    let top = cx.items(doc.get_ref(), "the file", &TABLES)?;
    let mut sweep = None;
    let mut params = None;
    let mut output = None;
    let mut derived = None;
    for (k, v) in top {
        match k.get_ref().as_ref() {
            "sweep" => sweep = Some((k, v)),
            "parameter" => params = Some((k, v)),
            "derived" => derived = Some((k, v)),
            _ => output = Some((k, v)),
        }
    }
    let Some((sk, sv)) = sweep else {
        return cx.err(0, "missing [sweep] table");
    };
    let DeValue::Table(st) = sv.get_ref() else {
        return cx.err(sk.span().start, "`sweep` must be a table");
    };
    let mut file = SweepFile {
        model: String::new(),
        mass: None,
        model_line: 0,
        mass_line: 0,
        run_line: 0,
        run: None,
        case: None,
        load_factor: None,
        load_factor_line: 0,
        sampling: Sampling::Factorial,
        parameters: Vec::new(),
        columns: Vec::new(),
        column_lines: Vec::new(),
        sensitivities: Vec::new(),
        sensitivity_lines: Vec::new(),
        sensitivity_control: SensitivityControl::default(),
        csv: None,
        max_points: None,
        max_points_line: 0,
        fast: None,
        derived: Vec::new(),
        hq: None,
        mode_system: ModeSystem::default(),
        lag_pair_lines: Vec::new(),
        kappa: None,
        polars: None,
    };
    let (mut sampling, mut samples, mut seed) = (None, None, None);
    // T2992: the polars' options, with their places.
    let (mut karman_tsien, mut wave_drag, mut extend) = (None, None, None);
    let mut model = None;
    for (k, v) in cx.items(st, "[sweep]", &SWEEP_KEYS)? {
        let key = k.get_ref().as_ref();
        match key {
            "model" => {
                model = Some(cx.string(key, v)?);
                file.model_line = cx.line(k.span().start);
            }
            "mass" => {
                file.mass = Some(cx.string(key, v)?);
                file.mass_line = cx.line(k.span().start);
            }
            "run" => {
                file.run = Some(cx.string(key, v)?);
                file.run_line = cx.line(k.span().start);
            }
            "case" => file.case = Some(cx.integer(key, v, 1)? as usize),
            "load_factor" => {
                file.load_factor = Some(cx.number(key, v)?);
                file.load_factor_line = cx.line(k.span().start);
            }
            "sampling" => {
                let s = cx.string(key, v)?;
                if !["factorial", "zip", "lhs"].contains(&s.as_str()) {
                    return cx.err(
                        v.span().start,
                        format!(
                            "`sampling` must be \"factorial\", \"zip\" or \"lhs\", not \"{s}\""
                        ),
                    );
                }
                sampling = Some((s, v.span().start));
            }
            "samples" => samples = Some((cx.integer(key, v, 1)? as usize, k.span().start)),
            "fast" => match v.get_ref() {
                DeValue::Boolean(b) => file.fast = Some(*b),
                _ => return cx.err(v.span().start, "`fast` must be true or false"),
            },
            "polars" => {
                file.polars = Some(SweepPolars {
                    file: cx.string(key, v)?,
                    line: cx.line(k.span().start),
                    karman_tsien: false,
                    wave_drag: None,
                    extend: false,
                    extend_line: 0,
                });
            }
            "extend_polars" => match v.get_ref() {
                DeValue::Boolean(b) => extend = Some((*b, k.span().start)),
                _ => return cx.err(v.span().start, "`extend_polars` must be true or false"),
            },
            "karman_tsien" => match v.get_ref() {
                DeValue::Boolean(b) => karman_tsien = Some((*b, k.span().start)),
                _ => return cx.err(v.span().start, "`karman_tsien` must be true or false"),
            },
            "wave_drag" => {
                let x = cx.number(key, v)?;
                if x <= 0.0 {
                    return cx.err(
                        v.span().start,
                        format!("`wave_drag` must be positive, not {x}"),
                    );
                }
                wave_drag = Some((x, k.span().start));
            }
            "max_points" => {
                file.max_points = Some(cx.integer(key, v, 1)? as usize);
                file.max_points_line = cx.line(k.span().start);
            }
            _ => seed = Some((cx.integer(key, v, 0)? as u64, k.span().start)),
        }
    }
    let Some(model) = model else {
        return cx.err(sk.span().start, "[sweep] needs `model`");
    };
    file.model = model;
    match &mut file.polars {
        Some(p) => {
            p.karman_tsien = karman_tsien.is_some_and(|(on, _)| on);
            p.wave_drag = wave_drag.map(|(x, _)| x);
            if let Some((on, at)) = extend {
                (p.extend, p.extend_line) = (on, cx.line(at));
            }
        }
        None => {
            for (key, at) in [
                ("karman_tsien", karman_tsien.map(|(_, at)| at)),
                ("wave_drag", wave_drag.map(|(_, at)| at)),
                ("extend_polars", extend.map(|(_, at)| at)),
            ] {
                if let Some(at) = at {
                    return cx.err(at, format!("`{key}` needs `polars`"));
                }
            }
        }
    }
    let lhs = matches!(&sampling, Some((s, _)) if s == "lhs");
    if let (false, Some((_, at))) = (lhs, samples.or(seed.map(|(s, at)| (s as usize, at)))) {
        return cx.err(at, "`samples` and `seed` go with sampling = \"lhs\" only");
    }
    file.sampling = match sampling.as_ref().map(|(s, _)| s.as_str()) {
        None | Some("factorial") => Sampling::Factorial,
        Some("zip") => Sampling::Zip,
        _ => {
            let at = sampling.as_ref().map_or(0, |(_, at)| *at);
            let Some((samples, _)) = samples else {
                return cx.err(at, "sampling = \"lhs\" needs `samples`");
            };
            let Some((seed, _)) = seed else {
                return cx.err(at, "sampling = \"lhs\" needs `seed`");
            };
            Sampling::Lhs { samples, seed }
        }
    };

    // Parameters.
    let Some((pk, pv)) = params else {
        return cx.err(sk.span().start, "no [[parameter]] tables");
    };
    let DeValue::Array(list) = pv.get_ref() else {
        return cx.err(
            pk.span().start,
            "`parameter` must be an array of tables ([[parameter]])",
        );
    };
    let read = |item: &Spanned<DeValue<'_>>,
                before: &[Parameter]|
     -> Result<Parameter, SweepError> {
        let DeValue::Table(t) = item.get_ref() else {
            return cx.err(
                item.span().start,
                "`parameter` must be an array of tables ([[parameter]])",
            );
        };
        let at = item.span().start;
        let (mut path, mut values, mut start, mut stop, mut count, mut step) =
            (None, None, None, None, None, None);
        for (k, v) in cx.items(t, "[[parameter]]", &PARAMETER_KEYS)? {
            let key = k.get_ref().as_ref();
            match key {
                "path" => path = Some(cx.string(key, v)?),
                "values" => {
                    let DeValue::Array(a) = v.get_ref() else {
                        return cx.err(v.span().start, "`values` must be an array of numbers");
                    };
                    if a.is_empty() {
                        return cx.err(v.span().start, "`values` is empty");
                    }
                    let xs = a
                        .iter()
                        .map(|x| cx.number("values", x))
                        .collect::<Result<Vec<_>, _>>()?;
                    values = Some((xs, k.span().start));
                }
                "start" => start = Some((cx.number(key, v)?, k.span().start)),
                "stop" => stop = Some((cx.number(key, v)?, k.span().start)),
                "count" => count = Some((cx.integer(key, v, 2)? as usize, k.span().start)),
                _ => step = Some((cx.number(key, v)?, k.span().start)),
            }
        }
        let Some(path) = path else {
            return cx.err(at, "[[parameter]] needs `path`");
        };
        if before.iter().any(|p| p.path == path) {
            return cx.err(at, format!("parameter `{path}` is swept twice"));
        }
        let values = if lhs {
            let extra = [
                values.as_ref().map(|(_, k)| *k),
                count.map(|(_, k)| k),
                step.map(|(_, k)| k),
            ];
            if let Some(k) = extra.into_iter().flatten().min() {
                return cx.err(k, "sampling = \"lhs\" takes `start` and `stop` only");
            }
            match (start, stop) {
                (Some((a, _)), Some((b, _))) if a < b => Values::Bounds { start: a, stop: b },
                (Some(_), Some((_, kb))) => {
                    return cx.err(kb, "`stop` must be greater than `start`");
                }
                _ => return cx.err(at, "sampling = \"lhs\" needs `start` and `stop`"),
            }
        } else {
            match (values, start, stop, count, step) {
                (Some((xs, _)), None, None, None, None) => Values::List(xs),
                (Some((_, k)), ..) => {
                    let other = [start, stop, count.map(|(c, k)| (c as f64, k)), step]
                        .into_iter()
                        .flatten()
                        .map(|(_, k)| k)
                        .min()
                        .unwrap_or(k);
                    return cx.err(other.max(k), "give `values` or `start`/`stop`, not both");
                }
                (None, Some((a, _)), Some((b, _)), Some((n, _)), None) => Values::Count {
                    start: a,
                    stop: b,
                    count: n,
                },
                (None, Some((a, _)), Some((b, _)), None, Some((h, kh))) => {
                    if h == 0.0 || (b - a) * h < 0.0 {
                        return cx.err(
                            kh,
                            "`step` must be nonzero and point from `start` to `stop`",
                        );
                    }
                    Values::Step {
                        start: a,
                        stop: b,
                        step: h,
                    }
                }
                (None, _, _, Some(_), Some((_, kh))) => {
                    return cx.err(kh, "give `count` or `step`, not both");
                }
                _ => {
                    return cx.err(at, "[[parameter]] needs `values`, or `start` and `stop` with `count` or `step`");
                }
            }
        };
        Ok(Parameter {
            path,
            values,
            line: cx.line(at),
        })
    };
    for item in list {
        if let Some(f) = &mut faults {
            match path_of(item) {
                Some(path) => f.names.push(path),
                None => f.unnamed = true,
            }
        }
        match (read(item, &file.parameters), &mut faults) {
            (Ok(p), _) => file.parameters.push(p),
            (Err(error), Some(f)) => f.tell(error),
            (Err(error), None) => return Err(error),
        }
    }
    if file.sampling == Sampling::Zip {
        let n = |p: &Parameter| p.values.len();
        if let Some(p) = file
            .parameters
            .iter()
            .find(|p| n(p) != n(&file.parameters[0]))
        {
            let error = SweepError {
                line: p.line,
                message: format!(
                    "sampling = \"zip\" needs equal counts: `{}` has {}, `{}` has {}",
                    p.path,
                    n(p),
                    file.parameters[0].path,
                    n(&file.parameters[0])
                ),
            };
            match &mut faults {
                Some(f) => f.tell(error),
                None => return Err(error),
            }
        }
    }

    // Derived values (T1551).
    if let Some((dk, dv)) = derived {
        let DeValue::Array(list) = dv.get_ref() else {
            return cx.err(dk.span().start, "`derived` must be [[derived]] tables");
        };
        // Those of refused parameters too: an expression with one is not at
        // fault.
        let (names, unnamed) = match &faults {
            Some(f) => (f.names.clone(), f.unnamed),
            None => (
                file.parameters.iter().map(|p| p.path.clone()).collect(),
                false,
            ),
        };
        let names: Vec<&str> = names.iter().map(String::as_str).collect();
        // The refusal, with the expression when that is what can't be read.
        type Refused = (SweepError, Option<String>);
        let read = |item: &Spanned<DeValue<'_>>, before: &[Derived]| -> Result<Derived, Refused> {
            let refuse = |at: usize, message: String| {
                let line = cx.line(at);
                Err((SweepError { line, message }, None))
            };
            let DeValue::Table(t) = item.get_ref() else {
                return refuse(
                    item.span().start,
                    "`derived` must be [[derived]] tables".into(),
                );
            };
            let at = item.span().start;
            let (mut path, mut expr) = (None, None);
            for (k, v) in cx
                .items(t, "[[derived]]", &DERIVED_KEYS)
                .map_err(|e| (e, None))?
            {
                let key = k.get_ref().as_ref();
                let text = cx.string(key, v).map_err(|e| (e, None))?;
                if key == "path" {
                    path = Some(text);
                } else {
                    expr = Some((text, v.span().start));
                }
            }
            let Some(path) = path else {
                return refuse(at, "[[derived]] needs `path`".into());
            };
            let Some((text, ex)) = expr else {
                return refuse(at, "[[derived]] needs `expr`".into());
            };
            if names.contains(&path.as_str()) {
                return refuse(at, format!("derived path `{path}` is also a parameter"));
            }
            if before.iter().any(|d| d.path == path) {
                return refuse(at, format!("path `{path}` is derived twice"));
            }
            match Expr::parse(&text, &names) {
                Ok(expr) => Ok(Derived {
                    path,
                    text,
                    expr,
                    line: cx.line(at),
                }),
                Err(m) => {
                    let (line, message) = (cx.line(ex), format!("`expr`: {m}"));
                    Err((SweepError { line, message }, Some(text)))
                }
            }
        };
        for item in list {
            match (read(item, &file.derived), &mut faults) {
                (Ok(d), _) => file.derived.push(d),
                // The name may be that of the parameter whose path can't be
                // read.
                (Err((_, Some(_))), Some(_)) if unnamed => {}
                (Err((error, expression)), Some(f)) => f.list.push(Fault { error, expression }),
                (Err((error, _)), None) => return Err(error),
            }
        }
    }

    // Output.
    let read = |file: &mut SweepFile| -> Result<(), SweepError> {
        let Some((ok, ov)) = output else {
            return Ok(());
        };
        let DeValue::Table(t) = ov.get_ref() else {
            return cx.err(ok.span().start, "`output` must be a table");
        };
        let (mut category, mut class) = (None, None);
        let (mut lag_at, mut pairs_at, mut system_at) = (None, None, None);
        let mut control_at: Option<(String, usize)> = None;
        let mut steps_at = None;
        for (k, v) in cx.items(t, "[output]", &OUTPUT_KEYS)? {
            let key = k.get_ref().as_ref();
            if key == "csv" {
                file.csv = Some(cx.string(key, v)?);
                continue;
            }
            // T1905: the category and class of the `sp_level` column.
            if key == "hq_category" || key == "hq_class" {
                let (known, slot, what): (&[&str], _, _) = if key == "hq_category" {
                    (&HQ_CATEGORIES, &mut category, "category")
                } else {
                    (&HQ_CLASSES, &mut class, "class")
                };
                let s = cx.string(key, v)?;
                if !known.contains(&s.as_str()) {
                    return cx.err(
                        v.span().start,
                        format!(
                            "`{key}` must be a MIL-F-8785C {what}: {}, not `{s}`",
                            known.join(", ")
                        ),
                    );
                }
                *slot = Some((s, v.span().start));
                continue;
            }
            // T1603: how the mode columns' system is built.
            if key == "approximate" || key == "rate_terms" {
                let DeValue::Boolean(b) = v.get_ref() else {
                    return cx.err(v.span().start, format!("`{key}` must be true or false"));
                };
                // T2992: as `volar modes --polars` refuses them.
                if *b && file.polars.is_some() {
                    let m = format!("`{key} = true` can't go with [sweep] `polars`");
                    return cx.err(k.span().start, m);
                }
                if *b {
                    system_at.get_or_insert((key, k.span().start));
                }
                if key == "approximate" {
                    file.mode_system.approximate = Some(*b);
                } else {
                    file.mode_system.rate_terms = Some(*b);
                }
                continue;
            }
            if key == "lag" {
                let s = cx.string(key, v)?;
                if !LAG_AXES.contains(&s.as_str()) {
                    return cx.err(
                        v.span().start,
                        format!("`lag` must be \"x\" or \"along\", not `{s}`"),
                    );
                }
                file.mode_system.lag = Some(s);
                lag_at = Some(k.span().start);
                continue;
            }
            // T2764: the surfaces that lag, by name.
            if key == "lag_pairs" {
                let DeValue::Array(a) = v.get_ref() else {
                    return cx.err(v.span().start, "`lag_pairs` must be an array of strings");
                };
                if a.is_empty() {
                    return cx.err(v.span().start, "`lag_pairs` must hold at least one pair");
                }
                for c in a {
                    let s = cx.string(key, c)?;
                    let Some(pair) = parse_lag_pair(&s) else {
                        return cx.err(
                            c.span().start,
                            format!(
                                "a lag pair is \"UPSTREAM:DOWNSTREAM\" surface names, not `{s}`"
                            ),
                        );
                    };
                    if file.mode_system.lag_pairs.contains(&pair) {
                        return cx.err(c.span().start, format!("lag pair `{s}` is listed twice"));
                    }
                    file.mode_system.lag_pairs.push(pair);
                    file.lag_pair_lines.push(cx.line(c.span().start));
                }
                pairs_at = Some(k.span().start);
                continue;
            }
            // T2680: the technology factor of `past_mcr`.
            if key == "kappa" {
                let x = cx.number(key, v)?;
                if x <= 0.0 {
                    return cx.err(v.span().start, format!("`kappa` must be positive, not {x}"));
                }
                // T2992: as `--kappa` and `--wave-drag`.
                if file.polars.as_ref().is_some_and(|p| p.wave_drag.is_some()) {
                    return cx.err(
                        k.span().start,
                        "`kappa` can't go with `wave_drag`, whose factor `past_mcr` takes",
                    );
                }
                file.kappa = Some(x);
                continue;
            }
            // T1559: the sensitivities' steps.
            if key == "sensitivity_steps" || key == "sensitivity_tol" {
                control_at.get_or_insert((key.to_string(), k.span().start));
                let positive = |v: &Spanned<DeValue<'_>>| {
                    let x = cx.number(key, v)?;
                    if x > 0.0 {
                        Ok(x)
                    } else {
                        cx.err(v.span().start, format!("`{key}` must be positive, not {x}"))
                    }
                };
                if key == "sensitivity_tol" {
                    file.sensitivity_control.tol = Some(positive(v)?);
                    continue;
                }
                let DeValue::Array(a) = v.get_ref() else {
                    return cx.err(
                        v.span().start,
                        "`sensitivity_steps` must be an array of numbers",
                    );
                };
                file.sensitivity_control.steps =
                    a.iter().map(positive).collect::<Result<_, _>>()?;
                steps_at = Some(k.span().start);
                continue;
            }
            let DeValue::Array(a) = v.get_ref() else {
                return cx.err(
                    v.span().start,
                    format!("`{key}` must be an array of strings"),
                );
            };
            for c in a {
                let name = cx.string(key, c)?;
                let line = cx.line(c.span().start);
                let (list, lines, what) = if key == "columns" {
                    (&mut file.columns, &mut file.column_lines, "column")
                } else {
                    (
                        &mut file.sensitivities,
                        &mut file.sensitivity_lines,
                        "sensitivity path",
                    )
                };
                if list.contains(&name) {
                    return cx.err(c.span().start, format!("{what} `{name}` is listed twice"));
                }
                list.push(name);
                lines.push(line);
            }
        }
        file.hq = match (category, class) {
            (Some((a, _)), Some((b, _))) => Some((a, b)),
            (Some((_, at)), None) => return cx.err(at, "`hq_category` needs `hq_class`"),
            (None, Some((_, at))) => return cx.err(at, "`hq_class` needs `hq_category`"),
            (None, None) => None,
        };
        // As `volar modes`, whose --lag needs --rate-terms.
        if let Some(at) = lag_at
            && file.mode_system.rate_terms != Some(true)
        {
            return cx.err(at, "`lag` needs `rate_terms = true`");
        }
        // T2764: and its --lag-pairs, which can't go with --lag.
        if let Some(at) = pairs_at {
            if file.mode_system.rate_terms != Some(true) {
                return cx.err(at, "`lag_pairs` needs `rate_terms = true`");
            }
            if lag_at.is_some() {
                return cx.err(at, "give `lag` or `lag_pairs`, not both");
            }
        }
        // T3155: as `volar modes --margins` refuses them.
        if let Some((key, at)) = system_at
            && let Some(c) = file.columns.iter().find(|c| is_margin(c))
        {
            return cx.err(at, format!("`{key} = true` can't go with the column `{c}`"));
        }
        // T1559: a step for every path.
        let n = file.sensitivities.len();
        if let Some((key, at)) = control_at.filter(|_| n == 0) {
            return cx.err(at, format!("`{key}` needs `sensitivities`"));
        }
        if let Some(at) = steps_at
            && file.sensitivity_control.steps.len() != n
        {
            let m = file.sensitivity_control.steps.len();
            return cx.err(
                at,
                format!(
                    "`sensitivity_steps` has {m} step{} for {n} sensitivity path{}",
                    if m == 1 { "" } else { "s" },
                    if n == 1 { "" } else { "s" }
                ),
            );
        }
        Ok(())
    };
    match (read(&mut file), faults) {
        (Err(error), Some(f)) => f.tell(error),
        (done, _) => done?,
    }
    Ok(file)
}

/// Writes a sweep file in `docs/sweep.md`'s layout: `[sweep]` (`model`,
/// then `mass`, `run`, `case` when given, `sampling` always, `samples`
/// and `seed` for `lhs`, `max_points`, `fast` and (T2992) the `polars` keys when given), one
/// `[[parameter]]` table per parameter (`path` then `values`, or
/// `start`/`stop` with `count` or `step`, or the bounds alone), each
/// table after a blank line, and `[output]` when there are columns, sensitivities, a
/// `csv`, (T1905) `hq_category` and `hq_class` or (T1603) `approximate`,
/// `rate_terms` or `lag`, or (T2680) `kappa` (all columns on one line). Numbers in Rust's shortest round-trip form, so
/// [`parse_sweep`] reads every value back bit for bit; strings as TOML
/// basic strings with escapes.
///
/// [`parse_sweep`] gives back the same file apart from the line fields
/// (`Parameter::line`, `SweepFile::column_lines`,
/// `SweepFile::max_points_line`), which are the written file's. A file
/// `parse_sweep` would refuse (an empty name, a seed above `i64::MAX`,
/// bounds without `lhs`) is written as it is and refused when read.
#[must_use]
pub fn write_sweep(file: &SweepFile) -> String {
    use std::fmt::Write as _;
    let mut out = String::from("[sweep]\n");
    let _ = writeln!(out, "model = {}", toml_string(&file.model));
    if let Some(m) = &file.mass {
        let _ = writeln!(out, "mass = {}", toml_string(m));
    }
    if let Some(r) = &file.run {
        let _ = writeln!(out, "run = {}", toml_string(r));
    }
    if let Some(c) = file.case {
        let _ = writeln!(out, "case = {c}");
    }
    if let Some(n) = file.load_factor {
        let _ = writeln!(out, "load_factor = {}", toml_float(n));
    }
    match file.sampling {
        Sampling::Factorial => out.push_str("sampling = \"factorial\"\n"),
        Sampling::Zip => out.push_str("sampling = \"zip\"\n"),
        Sampling::Lhs { samples, seed } => {
            let _ = writeln!(
                out,
                "sampling = \"lhs\"\nsamples = {samples}\nseed = {seed}"
            );
        }
    }
    if let Some(m) = file.max_points {
        let _ = writeln!(out, "max_points = {m}");
    }
    if let Some(b) = file.fast {
        let _ = writeln!(out, "fast = {b}");
    }
    if let Some(p) = &file.polars {
        let _ = writeln!(out, "polars = {}", toml_string(&p.file));
        if p.karman_tsien {
            out.push_str("karman_tsien = true\n");
        }
        if let Some(k) = p.wave_drag {
            let _ = writeln!(out, "wave_drag = {}", toml_float(k));
        }
        if p.extend {
            out.push_str("extend_polars = true\n");
        }
    }
    for p in &file.parameters {
        let _ = writeln!(out, "\n[[parameter]]\npath = {}", toml_string(&p.path));
        let _ = match &p.values {
            Values::List(xs) => {
                let list: Vec<String> = xs.iter().map(|x| toml_float(*x)).collect();
                writeln!(out, "values = [{}]", list.join(", "))
            }
            Values::Count { start, stop, count } => writeln!(
                out,
                "start = {}\nstop = {}\ncount = {count}",
                toml_float(*start),
                toml_float(*stop)
            ),
            Values::Step { start, stop, step } => writeln!(
                out,
                "start = {}\nstop = {}\nstep = {}",
                toml_float(*start),
                toml_float(*stop),
                toml_float(*step)
            ),
            Values::Bounds { start, stop } => writeln!(
                out,
                "start = {}\nstop = {}",
                toml_float(*start),
                toml_float(*stop)
            ),
        };
    }
    for d in &file.derived {
        let _ = writeln!(
            out,
            "\n[[derived]]\npath = {}\nexpr = {}",
            toml_string(&d.path),
            toml_string(&d.text)
        );
    }
    if !file.columns.is_empty()
        || file.csv.is_some()
        || !file.sensitivities.is_empty()
        || file.sensitivity_control != SensitivityControl::default()
        || file.hq.is_some()
        || file.mode_system != ModeSystem::default()
        || file.kappa.is_some()
    {
        out.push_str("\n[output]\n");
        if !file.columns.is_empty() {
            let list: Vec<String> = file.columns.iter().map(|c| toml_string(c)).collect();
            let _ = writeln!(out, "columns = [{}]", list.join(", "));
        }
        if !file.sensitivities.is_empty() {
            let list: Vec<String> = file.sensitivities.iter().map(|c| toml_string(c)).collect();
            let _ = writeln!(out, "sensitivities = [{}]", list.join(", "));
        }
        let control = &file.sensitivity_control;
        if !control.steps.is_empty() {
            let list: Vec<String> = control.steps.iter().map(|&x| toml_float(x)).collect();
            let _ = writeln!(out, "sensitivity_steps = [{}]", list.join(", "));
        }
        if let Some(tol) = control.tol {
            let _ = writeln!(out, "sensitivity_tol = {}", toml_float(tol));
        }
        if let Some((a, b)) = &file.hq {
            let _ = writeln!(
                out,
                "hq_category = {}\nhq_class = {}",
                toml_string(a),
                toml_string(b)
            );
        }
        for (key, on) in [
            ("approximate", file.mode_system.approximate),
            ("rate_terms", file.mode_system.rate_terms),
        ] {
            if let Some(on) = on {
                let _ = writeln!(out, "{key} = {on}");
            }
        }
        if let Some(l) = &file.mode_system.lag {
            let _ = writeln!(out, "lag = {}", toml_string(l));
        }
        if !file.mode_system.lag_pairs.is_empty() {
            let pairs = file.mode_system.lag_pairs.iter();
            let list: Vec<String> = pairs
                .map(|(a, b)| toml_string(&format!("{a}:{b}")))
                .collect();
            let _ = writeln!(out, "lag_pairs = [{}]", list.join(", "));
        }
        if let Some(k) = file.kappa {
            let _ = writeln!(out, "kappa = {}", toml_float(k));
        }
        if let Some(c) = &file.csv {
            let _ = writeln!(out, "csv = {}", toml_string(c));
        }
    }
    out
}

/// A TOML float in Rust's shortest round-trip form (`1.0`, `1e-7`,
/// `-0.0`); non-finite values as TOML's `inf`/`nan`, which
/// [`parse_sweep`] refuses.
fn toml_float(x: f64) -> String {
    if x.is_nan() {
        "nan".to_string()
    } else if x.is_infinite() {
        if x > 0.0 { "inf" } else { "-inf" }.to_string()
    } else {
        format!("{x:?}")
    }
}

/// A TOML basic string: `"` and `\\` escaped, control characters as
/// `\\b`, `\\t`, `\\n`, `\\f`, `\\r` or `\\uXXXX`.
fn toml_string(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\u{8}' => out.push_str("\\b"),
            '\t' => out.push_str("\\t"),
            '\n' => out.push_str("\\n"),
            '\u{c}' => out.push_str("\\f"),
            '\r' => out.push_str("\\r"),
            c if (c as u32) < 0x20 || c as u32 == 0x7f => {
                out.push_str(&format!("\\u{:04X}", c as u32));
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

impl Values {
    /// The number of values (a Latin-hypercube parameter's is its sweep's
    /// sample count, so it gives 0 here).
    #[must_use]
    pub fn len(&self) -> usize {
        match self {
            Self::List(v) => v.len(),
            Self::Count { count, .. } => *count,
            Self::Step { start, stop, step } => step_count(*start, *stop, *step),
            Self::Bounds { .. } => 0,
        }
    }

    /// True when [`Values::len`] is 0.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// The values (empty for [`Values::Bounds`]).
    #[must_use]
    pub fn values(&self) -> Vec<f64> {
        match self {
            Self::List(v) => v.clone(),
            Self::Count { start, stop, count } => (0..*count)
                .map(|i| {
                    if i + 1 == *count {
                        *stop
                    } else {
                        start + (stop - start) * i as f64 / (*count - 1) as f64
                    }
                })
                .collect(),
            Self::Step { start, stop, step } => (0..step_count(*start, *stop, *step))
                .map(|i| start + step * i as f64)
                .collect(),
            Self::Bounds { .. } => Vec::new(),
        }
    }
}

/// [`Values::len`] with `None` where it does not fit in a `usize`.
fn checked_len(v: &Values) -> Option<usize> {
    match *v {
        Values::Step { start, stop, step } => {
            let n = ((stop - start) / step + 1e-9).floor();
            // usize::MAX as f64 rounds up to 2^64, which no usize reaches.
            if n.is_finite() && n >= 0.0 && n < usize::MAX as f64 {
                (n as usize).checked_add(1)
            } else {
                None
            }
        }
        _ => Some(v.len()),
    }
}

/// Values from `start` by `step` up to `stop`, with a relative slack of
/// 1e-9 of a step so a bound reached by rounding counts.
fn step_count(start: f64, stop: f64, step: f64) -> usize {
    ((stop - start) / step + 1e-9).floor() as usize + 1
}

/// The files a sweep reads, in the words of `volar sweep --dry-run` and
/// `volar check`: `model M, mass X, run R`, `none` for a companion that does
/// not exist.
#[must_use]
pub fn files_line(model: &str, mass: Option<&str>, run: Option<&str>) -> String {
    let [mass, run] = [mass, run].map(|f| f.unwrap_or("none"));
    format!("model {model}, mass {mass}, run {run}")
}

impl SweepFile {
    /// What the sweep uses, as `volar check` lists it (T2758) and the Sweeps
    /// tree of VS Code shows it (T3096): [`files_line`] with the base run
    /// case, and where the file has them the section polars, the levels'
    /// category and class and how the mode columns' system is built.
    #[must_use]
    pub fn used_lines(&self, model: &str, mass: Option<&str>, run: Option<&str>) -> Vec<String> {
        let case = self.case.unwrap_or(1);
        let files = files_line(model, mass, run);
        let pulled = (self.load_factor).map_or(String::new(), |n| format!(", load factor {n}"));
        let mut lines = vec![format!("{files}, run case {case}{pulled}")];
        if let Some(p) = &self.polars {
            let kt = if p.karman_tsien { ", Karman-Tsien" } else { "" };
            let drag = (p.wave_drag).map_or(String::new(), |k| format!(", wave drag {k}"));
            let on = if p.extend {
                ", carried on past stall"
            } else {
                ""
            };
            lines.push(format!("polars {}{kt}{drag}{on}", p.file));
        }
        if let Some((category, class)) = &self.hq {
            lines.push(format!("levels: category {category}, class {class}"));
        }
        let system = &self.mode_system;
        let mut built = Vec::new();
        if system.approximate == Some(true) {
            built.push("approximate".to_string());
        }
        if system.rate_terms == Some(true) {
            built.push("rate terms".to_string());
        }
        if let Some(lag) = &system.lag {
            built.push(format!("lag {lag}"));
        }
        if !system.lag_pairs.is_empty() {
            let pairs = system.lag_pairs.iter().map(|(a, b)| format!("{a}:{b}"));
            built.push(format!("lag pairs {}", pairs.collect::<Vec<_>>().join(" ")));
        }
        if !built.is_empty() {
            lines.push(format!("mode system: {}", built.join(", ")));
        }
        lines
    }

    /// The derived values (T1551) at a point whose parameters have the
    /// values `row`, in [`SweepFile::derived`] order.
    ///
    /// # Errors
    /// The derived value's line and `"`expr` divides by zero"`.
    pub fn derived_values(&self, row: &[f64]) -> Result<Vec<f64>, SweepError> {
        self.derived
            .iter()
            .map(|d| {
                d.expr.eval(row).map_err(|_| SweepError {
                    line: d.line,
                    message: format!("`expr` of `{}` divides by zero", d.path),
                })
            })
            .collect()
    }

    /// T1935: the first derived value (T1551) that divides by zero at a
    /// point of [`SweepFile::points`], in point order then
    /// [`SweepFile::derived`] order, with
    /// [`SweepFile::derived_values`]' error; `None` when none does (and
    /// without derived values, without building the points).
    #[must_use]
    pub fn derived_error(&self) -> Option<SweepError> {
        if self.derived.is_empty() {
            return None;
        }
        self.points()
            .iter()
            .find_map(|row| self.derived_values(row).err())
    }

    /// The number of points [`SweepFile::points`] gives, without building
    /// them: the product of the parameters' counts for `factorial`, the
    /// first parameter's count for `zip` (the counts are equal in a file
    /// [`parse_sweep`] accepts), `samples` for `lhs`. `None` when the
    /// count does not fit in a `usize` (a factorial product, or a `step`
    /// too small for its range), so a caller can refuse a sweep too large
    /// before solving.
    #[must_use]
    pub fn point_count(&self) -> Option<usize> {
        match self.sampling {
            Sampling::Factorial => self
                .parameters
                .iter()
                .try_fold(1usize, |n, p| n.checked_mul(checked_len(&p.values)?)),
            Sampling::Zip => self
                .parameters
                .first()
                .map_or(Some(0), |p| checked_len(&p.values)),
            Sampling::Lhs { samples, .. } => Some(samples),
        }
    }

    /// The sweep's points: one row per point, one value per parameter (in
    /// file order). `factorial` takes every combination, the last
    /// parameter varying fastest; `zip` the k-th values together; `lhs` a
    /// Latin hypercube of `samples` points, each parameter's range cut into
    /// `samples` equal strata with one point in each, at a random place,
    /// strata shuffled per parameter, all from [`SplitMix64`] seeded with
    /// `seed`, so a seed gives the same points on every system.
    #[must_use]
    pub fn points(&self) -> Vec<Vec<f64>> {
        let lists: Vec<Vec<f64>> = self.parameters.iter().map(|p| p.values.values()).collect();
        match self.sampling {
            Sampling::Factorial => {
                let total: usize = lists.iter().map(Vec::len).product();
                (0..total)
                    .map(|mut i| {
                        let mut row = vec![0.0; lists.len()];
                        for (k, l) in lists.iter().enumerate().rev() {
                            row[k] = l[i % l.len()];
                            i /= l.len();
                        }
                        row
                    })
                    .collect()
            }
            Sampling::Zip => {
                let n = lists.first().map_or(0, Vec::len);
                (0..n)
                    .map(|i| lists.iter().map(|l| l[i]).collect())
                    .collect()
            }
            Sampling::Lhs { samples, seed } => {
                let mut rng = SplitMix64(seed);
                let mut rows = vec![vec![0.0; self.parameters.len()]; samples];
                for (k, p) in self.parameters.iter().enumerate() {
                    let Values::Bounds { start, stop } = p.values else {
                        continue;
                    };
                    let mut strata: Vec<usize> = (0..samples).collect();
                    // Fisher-Yates.
                    for i in (1..samples).rev() {
                        let j = (rng.next_u64() % (i as u64 + 1)) as usize;
                        strata.swap(i, j);
                    }
                    for (row, s) in rows.iter_mut().zip(strata) {
                        let u = (s as f64 + rng.next_f64()) / samples as f64;
                        row[k] = start + (stop - start) * u;
                    }
                }
                rows
            }
        }
    }
}

/// The SplitMix64 generator (Steele, Lea and Flood, 2014): a 64-bit state
/// advanced by a fixed odd constant and mixed, the same numbers on every
/// system. Used by [`SweepFile::points`] for Latin hypercubes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SplitMix64(pub u64);

impl SplitMix64 {
    /// The next 64 random bits.
    pub fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// A number in [0, 1) from the top 53 bits.
    pub fn next_f64(&mut self) -> f64 {
        (self.next_u64() >> 11) as f64 / (1u64 << 53) as f64
    }
}

/// The run-case names a sweep file's parameters may set, in the run file's
/// units: `alpha`, `beta` (degrees), `pb2V`, `qc2V`, `rb2V`, `Mach`, `CDo`
/// and (T3241) the center of gravity `X_cg`, `Y_cg`, `Z_cg`, in `Lunit`,
/// which is also the moment reference point.
/// Control and design names (`AvlFile`'s) come after them. (Moved here
/// from `volar_aero::sweep` by T1892, which re-exports it.)
pub const RUN_CASE_NAMES: [&str; 10] = [
    "alpha", "beta", "pb2V", "qc2V", "rb2V", "Mach", "CDo", "X_cg", "Y_cg", "Z_cg",
];

/// Whether a sweep parameter's `path` sets the run-case variable that
/// `volar runcases` calls `variable` (T2590): the rates are `pb/2V` there
/// and `pb2V` in a sweep file, and a control's name is cut to the 12 bytes
/// AVL keeps.
#[must_use]
pub fn sets_variable(path: &str, variable: &str) -> bool {
    let rate = |v: &str| match v {
        "pb/2V" => Some("pb2V"),
        "qc/2V" => Some("qc2V"),
        "rb/2V" => Some("rb2V"),
        _ => None,
    };
    if let Some(name) = rate(variable) {
        return path == name;
    }
    if RUN_CASE_NAMES.contains(&path) || RUN_CASE_NAMES.contains(&variable) {
        return path == variable;
    }
    let cut = &path.as_bytes()[..path.len().min(12)];
    cut.trim_ascii_end() == variable.as_bytes()
}

/// The trim targets a sweep file's parameters may set (T1560), with the
/// constraint each one is: the run file's `CL`, `CY`, `Cl roll mom`,
/// `Cm pitchmom` and `Cn yaw  mom`. A parameter so named gives the value
/// the base run case trims its variable to; a control or design variable
/// of the model with that name comes first.
pub const TARGET_NAMES: [(&str, crate::run::tables::Constraint); 5] = {
    use crate::run::tables::Constraint;
    [
        ("CL", Constraint::Cl),
        ("CY", Constraint::Cy),
        ("Cl", Constraint::RollMoment),
        ("Cm", Constraint::PitchMoment),
        ("Cn", Constraint::YawMoment),
    ]
};

/// The constraint of a [`TARGET_NAMES`] name.
#[must_use]
pub fn target_constraint(name: &str) -> Option<crate::run::tables::Constraint> {
    TARGET_NAMES
        .iter()
        .find(|(n, _)| *n == name)
        .map(|&(_, c)| c)
}

/// Why a [`TARGET_NAMES`] parameter is refused (T1560): `dropped` is the
/// variable the base run case trims to it when the sweep sets that
/// variable itself, else no variable of the base case is trimmed to it.
#[must_use]
pub fn target_refusal(name: &str, dropped: Option<&str>) -> String {
    match dropped {
        Some(v) => format!(
            "`{name}` is the trim target of `{v}`, which the sweep sets directly: sweep one of them"
        ),
        None => format!("`{name}` is a trim target, but the base run case trims no variable to it"),
    }
}

/// The header values of the `.avl` file that a run case holds its own of,
/// with the run-case name of each (T3242).
pub const HELD_NAMES: [(&str, &str); 4] = [
    ("Xref", "X_cg"),
    ("Yref", "Y_cg"),
    ("Zref", "Z_cg"),
    ("CDp", "CDo"),
];

/// Why a sweep refuses the header value `path` (T3242): the base run case
/// `case` (from 1) of the run file `run` has its own, which AVL takes, so
/// that every point would be the same. `None` for any other path.
#[must_use]
pub fn held_refusal(path: &str, case: usize, run: &std::path::Path) -> Option<String> {
    let (_, own) = HELD_NAMES.iter().find(|(p, _)| *p == path)?;
    Some(format!(
        "{}; sweep `{own}` instead",
        held_by(path, own, case, run)
    ))
}

fn held_by(path: &str, own: &str, case: usize, run: &std::path::Path) -> String {
    let run = run.file_name().unwrap_or_default().to_string_lossy();
    format!("`{path}` changes nothing here: run case {case} of {run} has its own, `{own}`")
}

/// Why there is no sensitivity to the header value `path` (T3244), as
/// [`held_refusal`]; `Mach` too, whose sweep is the run case's own.
#[must_use]
pub fn held_sensitivity(path: &str, case: usize, run: &std::path::Path) -> Option<String> {
    let mut names = HELD_NAMES.iter().chain([&("Mach", "Mach")]);
    let (_, own) = names.find(|(p, _)| *p == path)?;
    Some(format!("{}; leave it out", held_by(path, own, case, run)))
}

/// Why a sweep file's parameter `name` is refused when it names nothing in
/// a model with these `controls` and `designs` (T2921), with the name meant
/// ([`parameter_meant`]).
#[must_use]
pub fn unknown_parameter(name: &str, controls: &[&str], designs: &[&str]) -> String {
    format!(
        "`{name}` is not a run-case variable, control or design variable{}",
        crate::avl::bind::meant(parameter_meant(name, controls, designs))
    )
}

/// The run-case variable, control, design variable, trim target or header
/// value of a model with these `controls` and `designs` that `name` is in
/// another case or a letter or two off (T2921): the nearest, in that order
/// on a tie; none when two of a kind are as near.
#[must_use]
pub fn parameter_meant(name: &str, controls: &[&str], designs: &[&str]) -> Option<String> {
    let targets = TARGET_NAMES.map(|(n, _)| n);
    let header = &crate::avl::bind::HEADER_KEYS;
    crate::avl::bind::meant_of(
        name,
        &[&RUN_CASE_NAMES, controls, designs, &targets, header],
    )
}

/// AVL's own label of a total, and the output column that holds it (T2930;
/// T2595 has the moments).
const AVL_LABELS: [(&str, &str); 8] = [
    ("CLtot", "CL"),
    ("CDtot", "CD"),
    ("CYtot", "CY"),
    ("Cmtot", "Cm"),
    ("Cltot", "Cl_std"),
    ("Cntot", "Cn_std"),
    ("Cl'tot", "Cl_stab"),
    ("Cn'tot", "Cn_stab"),
];

/// The output column of `columns` meant by `name` (T2930): the one AVL calls
/// `name`, if it is one of them, or the one it is in another case or a letter
/// or two off; none when two are as near.
#[must_use]
pub fn column_meant(name: &str, columns: &[&str]) -> Option<String> {
    let label =
        (AVL_LABELS.iter()).find(|(label, column)| *label == name && columns.contains(column));
    match label {
        Some((_, column)) => Some((*column).to_string()),
        None => crate::avl::bind::meant_of(name, &[columns]),
    }
}

/// [`column_meant`] as the end of a refusal of `name`, empty when none is
/// meant.
#[must_use]
pub fn column_hint(name: &str, columns: &[&str]) -> String {
    crate::avl::bind::meant(column_meant(name, columns))
}

/// The one of `names` meant by `name`, in another case or a letter or two off,
/// as the end of a refusal (T2931); empty when none is, or two are as near.
#[must_use]
pub fn name_hint(name: &str, names: &[&str]) -> String {
    crate::avl::bind::meant(crate::avl::bind::meant_of(name, &[names]))
}

/// The CSV column of the parameter `path`: the path itself, or for a
/// [`TARGET_NAMES`] name `target(CL)`, apart from the output column `CL`
/// (T1560).
#[must_use]
pub fn parameter_column(path: &str) -> String {
    match target_constraint(path) {
        Some(_) => format!("target({path})"),
        None => path.to_string(),
    }
}

/// The geometries and design sets a sweep's points make (T1556), as
/// `volar sweep --dry-run` reports them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PointGroups {
    /// The parameters that are model paths, in the file's order, then
    /// (T2593) the `[[derived]]` paths.
    pub model_paths: Vec<String>,
    /// How many geometries the points build: their distinct model-path and
    /// derived values (bit for bit), 1 without either.
    pub geometries: usize,
    /// The parameters that are design variables, in the file's order.
    pub designs: Vec<String>,
    /// How many distinct design-variable settings the points hold (bit
    /// for bit), 1 without design parameters.
    pub design_sets: usize,
}

/// The [`PointGroups`] of `sweep` over the model `file`: a parameter is a
/// design variable when `file` names it, a model path when it is no
/// run-case, control or design name and [`crate::avl::is_model_path`]
/// says so (as `volar_aero::sweep::sweep_file_csv_models_with` splits them); the points
/// are those of [`SweepFile::points`].
#[must_use]
pub fn point_groups(sweep: &SweepFile, file: &crate::avl::AvlFile) -> PointGroups {
    let controls = file.control_names();
    let designs = file.design_names();
    let paths: Vec<&str> = sweep.parameters.iter().map(|p| p.path.as_str()).collect();
    let is_design =
        |p: &str| !RUN_CASE_NAMES.contains(&p) && !controls.contains(&p) && designs.contains(&p);
    let is_model = |p: &str| {
        !RUN_CASE_NAMES.contains(&p)
            && !controls.contains(&p)
            && !designs.contains(&p)
            && crate::avl::is_model_path(p)
    };
    let model: Vec<usize> = (0..paths.len()).filter(|&k| is_model(paths[k])).collect();
    let design: Vec<usize> = (0..paths.len()).filter(|&k| is_design(paths[k])).collect();
    let points = sweep.points();
    let distinct = |cols: &[usize]| {
        let seen: std::collections::HashSet<Vec<u64>> = points
            .iter()
            .map(|p| cols.iter().map(|&k| p[k].to_bits()).collect())
            .collect();
        seen.len().max(1)
    };
    // T2593: a derived value moves the geometry too, whatever it depends on.
    let geometries = {
        let seen: std::collections::HashSet<Vec<u64>> = points
            .iter()
            .map(|p| {
                let derived = sweep.derived_values(p).unwrap_or_default();
                let own = model.iter().map(|&k| p[k]);
                own.chain(derived).map(f64::to_bits).collect()
            })
            .collect();
        seen.len().max(1)
    };
    PointGroups {
        model_paths: model
            .iter()
            .map(|&k| paths[k].to_string())
            .chain(sweep.derived.iter().map(|d| d.path.clone()))
            .collect(),
        geometries,
        designs: design.iter().map(|&k| paths[k].to_string()).collect(),
        design_sets: distinct(&design),
    }
}
