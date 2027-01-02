//! The per-case JSON of `volar modes --json` (T2200, moved from the
//! binary's modes.rs): each mode's eigenvalue, eigenvector, name and time
//! scales, with the options' condition numbers, mass sensitivities and
//! MIL-F-8785C levels, so the Python module (T2201) gives the same JSON.

use serde_json::Value;
use volar_dyn::eigen::{Mode, eigenmodes};
use volar_dyn::names::{ModeInfo, mode_infos, mode_shape};
use volar_dyn::sysmat::{ip, je};
use volar_dyn::{Eigenvalue, eigenvalues};

use crate::cli::Levels;
use crate::dynamics::CaseSystem;

/// A number as `volar`'s JSON writes it: a JSON number, or the strings
/// `NaN`, `Infinity` and `-Infinity` for the values JSON has none for.
pub fn number(v: f64) -> Value {
    match serde_json::Number::from_f64(v) {
        Some(n) => Value::Number(n),
        None if v.is_nan() => "NaN".into(),
        None if v > 0.0 => "Infinity".into(),
        None => "-Infinity".into(),
    }
}

/// The eigenvalues' order `volar modes` lists them in: by real part, the
/// positive imaginary part of a pair first.
pub fn order(a: &Eigenvalue, b: &Eigenvalue) -> std::cmp::Ordering {
    a.re.total_cmp(&b.re).then(b.im.total_cmp(&a.im))
}

/// `items` (eigenvalues or modes of the system matrix `a`) in EISPACK
/// RG's order, as AVL's MODE menu lists them (T1302, through
/// `volar_dyn::eispack::rg_order`, as `eigenmodes_rg_order` orders
/// modes); unchanged when RG does not converge.
pub fn rg_ordered<T>(
    a: &[[f64; volar_dyn::NSYS]; volar_dyn::NSYS],
    items: Vec<T>,
    value: impl Fn(&T) -> (f64, f64),
) -> Vec<T> {
    let rows: Vec<Vec<f64>> = a.iter().map(|r| r.to_vec()).collect();
    let values: Vec<(f64, f64)> = items.iter().map(&value).collect();
    let Some(order) = volar_dyn::eispack::rg_order(&rows, &values) else {
        return items;
    };
    let mut slots: Vec<Option<T>> = items.into_iter().map(Some).collect();
    order
        .into_iter()
        .map(|j| slots[j].take().expect("each item once"))
        .collect()
}

/// The state names of an eigenvector, in AVL's state order, as MODE's
/// listing (`EIGLST`) labels them.
pub const STATE_NAMES: [(&str, usize); 12] = [
    ("u", je::U),
    ("w", je::W),
    ("q", je::Q),
    ("the", je::TH),
    ("v", je::V),
    ("p", je::P),
    ("r", je::R),
    ("phi", je::PH),
    ("x", je::X),
    ("y", je::Y),
    ("z", je::Z),
    ("psi", je::PS),
];

/// `--json`'s `modes` of a case (T857): each mode's eigenvalue and
/// unit-norm eigenvector (`volar_dyn::eigen::eigenmodes`), in the order of
/// the eigenvalues, with its name and time scales (T742:
/// `volar_dyn::names::mode_infos` at the speed `vee`; `null` where a mode
/// has none). T3026: a short period, and T3370: a Dutch roll, of two
/// real roots has `pair_frequency` and `pair_damping_ratio` too, those of
/// the two as one motion
/// ([`overdamped_pair`]).
pub fn modes_json(modes: &[Mode], vee: f64) -> serde_json::Value {
    let infos = mode_infos(modes, vee);
    let pairs = OVERDAMPED.map(|name| (name, overdamped_pair(&infos, name)));
    let opt = |v: Option<f64>| v.map_or(serde_json::Value::Null, number);
    modes
        .iter()
        .zip(&infos)
        .map(|(m, info)| {
            let vector: Vec<serde_json::Value> = STATE_NAMES
                .iter()
                .map(|(name, j)| {
                    let c = m.vector[*j];
                    serde_json::json!({"state": name, "re": number(c.re), "im": number(c.im)})
                })
                .collect();
            let mut mode = serde_json::json!({
                "re": number(m.value.re),
                "im": number(m.value.im),
                "vector": vector,
                "name": serde_json::to_value(info.name).expect("a mode name serializes"),
                "natural_frequency": number(info.natural_frequency),
                "damping_ratio": number(info.damping_ratio),
                "period": opt(info.period),
                "time_to_half": opt(info.time_to_half),
                "time_to_double": opt(info.time_to_double),
            });
            let pair = pairs.iter().find(|(name, _)| *name == info.name);
            if let Some((_, Some((w, zeta)))) = pair.copied() {
                mode["pair_frequency"] = number(w);
                mode["pair_damping_ratio"] = number(zeta);
            }
            mode
        })
        .collect()
}

/// The modes that can be two real roots which are one motion (T3370).
pub const OVERDAMPED: [volar_dyn::ModeName; 2] = [
    volar_dyn::ModeName::ShortPeriod,
    volar_dyn::ModeName::DutchRoll,
];

/// The natural frequency (rad/s) and damping ratio of a mode `name` (one of
/// [`OVERDAMPED`]) that is two real roots, as one motion
/// ([`volar_dyn::hq::mode_pair`]; both `NaN` when one of them grows). `None`
/// for an oscillation.
#[must_use]
pub fn overdamped_pair(
    infos: &[volar_dyn::names::ModeInfo],
    name: volar_dyn::ModeName,
) -> Option<(f64, f64)> {
    let real = |i: &&volar_dyn::names::ModeInfo| i.name == name && i.period.is_none();
    (infos.iter().filter(real).count() == 2)
        .then(|| volar_dyn::hq::mode_pair(infos, name))
        .flatten()
}

/// `volar modes --system --json`'s `matrices` of a case (T2767): the state
/// and control names, and A and B row by row at full precision, in the axes
/// of the modes' `vector` (the `--system` text's u, w, p, r, x and z change
/// sign).
pub fn matrices_json(system: &volar_dyn::sysmat::StateSpace, controls: &[&str]) -> Value {
    let row = |r: &mut dyn Iterator<Item = f64>| -> Vec<Value> { r.map(number).collect() };
    let (a, b): (Vec<_>, Vec<_>) = STATE_NAMES
        .iter()
        .map(|&(_, i)| {
            (
                row(&mut STATE_NAMES.iter().map(|&(_, j)| system.a[i][j])),
                row(&mut system.b[i][..controls.len()].iter().copied()),
            )
        })
        .unzip();
    serde_json::json!({
        "states": STATE_NAMES.map(|(n, _)| n),
        "controls": controls,
        "a": a,
        "b": b,
    })
}

/// The JSON key of a mass property (`--mass-sensitivities`, T1906).
pub fn mass_key(p: volar_dyn::eigen::MassParameter) -> &'static str {
    use volar_dyn::eigen::MassParameter as P;
    match p {
        P::Mass => "mass",
        P::Ixx => "ixx",
        P::Iyy => "iyy",
        P::Izz => "izz",
        P::Ixy => "ixy",
        P::Iyz => "iyz",
        P::Izx => "izx",
    }
}

/// What `--levels` (T1613) rates the modes with: the category and class,
/// and the level-flight load factor per angle of attack of the case's
/// system (`volar_dyn::hq::lift_and_slope`).
#[derive(Debug, Clone, Copy)]
pub struct Hq {
    /// The category and class.
    pub levels: Levels,
    /// The level-flight load factor per radian of angle of attack.
    pub n_alpha: f64,
}

impl Hq {
    /// The case's rating for `levels`.
    pub fn of(inputs: &volar_dyn::sysmat::SysInputs, levels: Levels) -> Self {
        let (cl, cl_a) = volar_dyn::hq::lift_and_slope(inputs);
        Self {
            levels,
            n_alpha: volar_dyn::hq::load_factor_per_alpha(cl, cl_a),
        }
    }

    /// The mode's MIL-F-8785C level.
    pub fn level(&self, info: &volar_dyn::names::ModeInfo) -> volar_dyn::hq::Level {
        volar_dyn::hq::mode_level(info, self.levels.0, self.levels.1)
    }

    /// The short period's control anticipation parameter and pair level,
    /// of a case's modes `infos` (T2754: two real roots as one motion,
    /// [`volar_dyn::hq::short_period_pair`]).
    pub fn short_period(
        &self,
        infos: &[volar_dyn::names::ModeInfo],
    ) -> (f64, volar_dyn::hq::Level) {
        let (w, zeta) = volar_dyn::hq::short_period_pair(infos).unwrap_or((f64::NAN, f64::NAN));
        (
            volar_dyn::hq::control_anticipation(w, self.n_alpha),
            volar_dyn::hq::short_period_pair_level(
                zeta,
                w,
                self.n_alpha,
                self.levels.0,
                self.levels.1,
            ),
        )
    }

    /// Adds `level` to the JSON of `info`, a mode of `infos`, for the short period `cap`,
    /// `n_alpha` and `pair_level`, and for the Dutch roll `roll_sideslip`,
    /// `omega2_phi_beta` and `damping_frequency_rise`, and for the roll mode `time_constant`.
    pub fn add_json(
        &self,
        m: &mut serde_json::Value,
        info: &volar_dyn::names::ModeInfo,
        infos: &[volar_dyn::names::ModeInfo],
    ) {
        let level = |l| serde_json::to_value(l).expect("a level serializes");
        m["level"] = level(self.level(info));
        // T2238: the level's meaning, as the table prints it (T2236).
        m["level_words"] = serde_json::Value::String(level_meaning(self.level(info)).into());
        // T1993: the requirement the level was judged by.
        m["requirement"] = serde_json::Value::String(volar_dyn::hq::requirement(info.name).into());
        if info.name == volar_dyn::ModeName::ShortPeriod {
            let (cap, pair) = self.short_period(infos);
            m["cap"] = number(cap);
            m["n_alpha"] = number(self.n_alpha);
            m["pair_level"] = level(pair);
        }
        // T2749: what Table VII judges; null for one that does not decay.
        if info.name == volar_dyn::ModeName::Roll {
            m["time_constant"] = info.time_to_half.map_or(serde_json::Value::Null, |t| {
                number(t / std::f64::consts::LN_2)
            });
        }
        // T2732: what Table VI's last footnote takes.
        if let Some(ratio) = info.roll_sideslip {
            let w = info.natural_frequency;
            let rise = volar_dyn::hq::dutch_roll_product_rise(w, ratio);
            m["roll_sideslip"] = number(ratio);
            m["omega2_phi_beta"] = number(volar_dyn::hq::omega2_phi_beta(w, ratio));
            m["damping_frequency_rise"] = rise.iter().map(|&x| number(x)).collect();
        }
    }
}

/// The category and class of `levels` as `--levels` names them (T1914): the
/// `levels` of `volar modes --json` and `volar locus --json`.
#[must_use]
pub fn levels_json(levels: Levels) -> serde_json::Value {
    use volar_dyn::hq::{AircraftClass as K, Category as C};
    let category = match levels.0 {
        C::A => "A",
        C::B => "B",
        C::C => "C",
    };
    let class = match levels.1 {
        K::I => "I",
        K::IIL => "IIL",
        K::IIC => "IIC",
        K::III => "III",
        K::IV => "IV",
    };
    serde_json::json!({"category": category, "class": class})
}

/// T2238: a level's meaning, [`volar_aero::sweep::LEVEL_WORDS`]
/// (`"acceptable"` for Level 2).
#[must_use]
pub fn level_meaning(l: volar_dyn::hq::Level) -> &'static str {
    use volar_dyn::hq::Level;
    let k = match l {
        Level::One => 0,
        Level::Two => 1,
        Level::Three => 2,
        Level::Worse => 3,
    };
    volar_aero::sweep::LEVEL_WORDS[k]
}

/// The options of `volar modes --json` that change a case's modes.
#[derive(Debug, Clone, Copy, Default)]
pub struct CaseOptions {
    /// `--order eispack` (T1302): EISPACK RG's order.
    pub eispack: bool,
    /// `--conditions` (T1191): each mode's eigenvalue condition number.
    pub conditions: bool,
    /// `--levels` (T1613): each mode's MIL-F-8785C level.
    pub levels: Option<Levels>,
    /// `--mass-sensitivities` (T1906): each mode's eigenvalue change per
    /// unit of each mass property.
    pub mass_sensitivities: bool,
    /// `--cg-margin` (T2817, T2820): the case's `cg_margin`, which
    /// [`case_json`] adds and [`modes_value`] does not.
    pub cg_margin: bool,
    /// `--margins FROM,TO` (T3126): the case's `margins`, from [`case_json`]
    /// too.
    pub margins: Option<(f64, f64)>,
    /// `--shapes` (T3095): each mode's shape for display.
    pub shapes: bool,
    /// `--closed-forms` (T3780): each mode's textbook closed form.
    pub closed_forms: bool,
}

/// The closed forms of a mode (T3780): `volar_dyn::approx`'s, and for the
/// phugoid the one with the lag, for the Dutch roll the one with the roll
/// (T3783); each with its distance from the mode over the mode's size.
fn closed_forms(
    mode: &Mode,
    info: &ModeInfo,
    ap: &volar_dyn::approx::Approximations,
) -> ((Eigenvalue, f64), Option<(Eigenvalue, f64)>) {
    use volar_dyn::approx::{approximation_of, nearer_form_of, off_by};
    let full = mode.value;
    let of = |a: Eigenvalue| (a, off_by(a, full));
    (
        of(approximation_of(ap, info.name, full)),
        nearer_form_of(ap, info.name, full).map(of),
    )
}

/// What the nearer form of a mode counts: `with roll`, `with lag`.
fn what_it_counts(info: &ModeInfo) -> &'static str {
    match info.name {
        volar_dyn::ModeName::DutchRoll => "roll",
        _ => "lag",
    }
}

/// A mode's `closed_form` in `volar modes --closed-forms --json`.
fn closed_form_json(mode: &Mode, info: &ModeInfo, ap: &volar_dyn::approx::Approximations) -> Value {
    let one = |(a, off): (Eigenvalue, f64)| serde_json::json!({"re": number(a.re), "im": number(a.im), "off_by": number(off)});
    let (own, nearer) = closed_forms(mode, info, ap);
    let mut v = one(own);
    if let Some(n) = nearer {
        v[format!("with_{}", what_it_counts(info))] = one(n);
    }
    v
}

/// What `volar modes --closed-forms --table` adds under a case's table (T3780):
/// per mode (a pair once, in the table's order) its closed form from the
/// system `a` and how far that is from the mode, then the
/// [`closed_form_limits`] at the case's `bank`.
#[must_use]
pub fn closed_forms_text(
    modes: &[Mode],
    infos: &[ModeInfo],
    a: &[[f64; volar_dyn::sysmat::NSYS]; volar_dyn::sysmat::NSYS],
    bank: f64,
) -> String {
    let ap = volar_dyn::approx::mode_approximations(a);
    let mut out =
        String::from("   textbook closed forms of these modes, and how far off they are\n");
    out += &format!(
        "   {:<13}{:>12}{:>12}{:>12}\n",
        "", "real", "imag", "off by"
    );
    let mut line = |name: &str, (a, off): (Eigenvalue, f64)| {
        out += &format!(
            "   {name:<13}{:>12.4e}{:>12.4e}{:>10.1} %\n",
            a.re,
            a.im,
            100.0 * off
        );
    };
    for (m, i) in modes.iter().zip(infos).filter(|(m, _)| m.value.im >= 0.0) {
        let (own, nearer) = closed_forms(m, i, &ap);
        line(i.name.label(), own);
        if let Some(n) = nearer {
            line(&format!("  with {}", what_it_counts(i)), n);
        }
    }
    for limit in closed_form_limits(modes, infos, bank) {
        out += &format!("   {limit}\n");
    }
    out
}

/// The bank angle, in degrees, from which the closed forms are of little use
/// (T3787, T3792): bd's spiral is 24 % off there and 91 % at 20.
const BANKED: f64 = 10.0;

/// How many times faster than the phugoid's faster root the short period's
/// slower one must be, for the closed forms to take four real roots apart as a
/// fast and a slow pair (T3792): bd2's run case 4 has 14 and its forms are
/// within 5 %, its cases 5, 6 and 7 have 6, 3 and 1.4 and are 12 to 37 % off.
const APART: f64 = 10.0;

/// Why the closed forms of a run case's `modes`, named `infos`, at a bank angle
/// of `bank` degrees are of little use (T3792): the lines below their table and
/// the strings of `closed_form_limits`. None where they will do.
#[must_use]
pub fn closed_form_limits(modes: &[Mode], infos: &[ModeInfo], bank: f64) -> Vec<String> {
    const PAGE: &str = "(see docs/dynamics.md, \"When a formula will do\")";
    let mut said = Vec::new();
    // A trimmed bank comes back from radians: 10 deg may lack its last bit.
    if bank.abs() >= BANKED * (1.0 - 1e-9) {
        said.push(format!(
            "banked {} deg: the closed forms are for straight flight, and those of the spiral \
             and the phugoid can be far off {PAGE}",
            three_digits(bank)
        ));
    }
    let real = |name| {
        let of = modes.iter().zip(infos).filter(move |(_, i)| i.name == name);
        let sizes: Vec<f64> = (of.filter(|(m, _)| m.value.im == 0.0))
            .map(|(m, _)| m.value.re.abs())
            .collect();
        sizes
    };
    let short = real(volar_dyn::ModeName::ShortPeriod);
    let phugoid = real(volar_dyn::ModeName::Phugoid);
    if let ([a, b], [c, d]) = (&short[..], &phugoid[..])
        && a.min(*b) < APART * c.max(*d)
    {
        said.push(format!(
            "the short period and the phugoid are four real roots close to each other, which \
             their closed forms take apart as a fast and a slow pair {PAGE}"
        ));
    }
    said
}

/// The key `closed_form_limits` of a run case in `v`; none without a line.
pub fn add_closed_form_limits(v: &mut Value, limits: &[String]) {
    if !limits.is_empty() {
        v["closed_form_limits"] = serde_json::json!(limits);
    }
}

/// Two or more oscillations of a run case that go by the same name (T3784), as
/// two motions of a steady sideslip or a banked turn can.
#[derive(Debug, Clone, PartialEq)]
pub struct SameName {
    /// Their name.
    pub name: volar_dyn::ModeName,
    /// Their natural frequencies, rad/s, in the order of the modes.
    pub frequencies: Vec<f64>,
    /// How far the name's closed form is from each, over the mode's size: the
    /// one that counts the lag or the roll where the name has one.
    pub off_by: Vec<f64>,
    /// The one it is nearest to, from 0.
    pub nearest: usize,
}

/// `x` with three digits.
fn three_digits(x: f64) -> String {
    let short = format!("{x:.2e}").parse::<f64>();
    short.map_or_else(|_| x.to_string(), |x| x.to_string())
}

impl SameName {
    /// The note under the modes' table.
    #[must_use]
    pub fn note(&self) -> String {
        let listed = |all: Vec<String>| {
            let (last, first) = all.split_last().expect("two or more");
            format!("{} and {last}", first.join(", "))
        };
        let at = |x: &f64| three_digits(*x);
        let with = match self.name {
            volar_dyn::ModeName::DutchRoll => " with the roll",
            volar_dyn::ModeName::Phugoid => " with the lag",
            _ => "",
        };
        format!(
            "{} oscillations named {}, at {} rad/s (see docs/dynamics.md, \"Names in a banked \
             turn\"): the closed form{with} is {} off, nearest to the one at {}",
            self.frequencies.len(),
            self.name.label(),
            listed(self.frequencies.iter().map(at).collect()),
            listed((self.off_by.iter().map(|o| format!("{:.0} %", 100.0 * o))).collect()),
            at(&self.frequencies[self.nearest]),
        )
    }
}

/// The [`SameName`]s among a run case's `modes`, named `infos`, of the system
/// `a`: the airplane's modes alone, a pair counted once.
#[must_use]
pub fn same_names(
    modes: &[Mode],
    infos: &[ModeInfo],
    a: &[[f64; volar_dyn::sysmat::NSYS]; volar_dyn::sysmat::NSYS],
) -> Vec<SameName> {
    let ap = volar_dyn::approx::mode_approximations(a);
    let mut found: Vec<SameName> = Vec::new();
    let turning = modes.iter().zip(infos).filter(|(m, _)| m.value.im > 0.0);
    for (m, i) in turning.filter(|(_, i)| i.name.is_airplanes()) {
        let (own, nearer) = closed_forms(m, i, &ap);
        let (_, off) = nearer.unwrap_or(own);
        match found.iter_mut().find(|f| f.name == i.name) {
            Some(f) => {
                if off < f.off_by[f.nearest] {
                    f.nearest = f.off_by.len();
                }
                f.frequencies.push(i.natural_frequency);
                f.off_by.push(off);
            }
            None => found.push(SameName {
                name: i.name,
                frequencies: vec![i.natural_frequency],
                off_by: vec![off],
                nearest: 0,
            }),
        }
    }
    found.retain(|f| f.frequencies.len() > 1);
    found
}

/// The key `same_name` of a run case in `v`; none without two oscillations of
/// one name (T3784).
pub fn add_same_names(v: &mut Value, found: &[SameName]) {
    if found.is_empty() {
        return;
    }
    let one = |f: &SameName| {
        let all = |x: &[f64]| x.iter().map(|x| number(*x)).collect::<Vec<_>>();
        serde_json::json!({
            "name": f.name,
            "frequencies": all(&f.frequencies),
            "off_by": all(&f.off_by),
            "nearest": f.nearest + 1,
            "note": f.note(),
        })
    };
    v["same_name"] = found.iter().map(one).collect();
}

/// A mode's `shape` in `volar modes --shapes --json` (T3095):
/// `volar_dyn::names::mode_shape`'s amplitudes and phases, or null when the
/// angle they are over does not move.
fn shape_json(mode: &Mode, info: &ModeInfo, vee: f64) -> Value {
    let Some(shape) = mode_shape(mode, info.name, vee) else {
        return Value::Null;
    };
    let states = STATE_NAMES.map(|(name, j)| {
        serde_json::json!({
            "state": name,
            "amplitude": number(shape.amplitude(j)),
            "phase": match stands_still(&shape, j) {
                true => Value::Null,
                false => number(shape.phase_degrees(j)),
            },
        })
    });
    serde_json::json!({ "over": state_name(shape.reference), "states": states })
}

/// The name of state `j` in [`STATE_NAMES`].
fn state_name(j: usize) -> &'static str {
    STATE_NAMES
        .iter()
        .find(|(_, i)| *i == j)
        .map_or("?", |(name, _)| name)
}

/// The share of a mode's largest amplitude below which a state stands still:
/// rounding in the eigenvector, as in the lateral states of a symmetric
/// airplane's phugoid. `--shapes --table` prints 0 and no phase for it, and
/// the JSON has null for its phase (T3225).
const STANDS_STILL: f64 = 1e-10;

/// Whether only rounding moves state `j` in the mode ([`STANDS_STILL`]).
fn stands_still(shape: &volar_dyn::names::ModeShape, j: usize) -> bool {
    let most = (0..STATE_NAMES.len()).map(|i| shape.amplitude(i));
    shape.amplitude(j) <= STANDS_STILL * most.fold(0.0, f64::max)
}

/// What `volar modes --shapes --table` adds under a case's table (T3095): a
/// row per state and a column per mode (a pair once, in the table's order)
/// with the state's amplitude and phase over the pitch or the bank angle's.
/// A mode whose angle does not move has only dashes and a line that says so.
pub fn shapes_text(modes: &[Mode], infos: &[ModeInfo], vee: f64) -> String {
    let shown: Vec<_> = modes
        .iter()
        .zip(infos)
        .filter(|(m, _)| m.value.im >= 0.0)
        .map(|(m, i)| (i.name.label(), mode_shape(m, i.name, vee)))
        .collect();
    let mut out = String::from(
        "   mode shapes: amplitude and phase (degrees) of each state over the angle named\n   \
         (u, v and w over the speed V, p, q and r over the mode's frequency, \
         x, y and z over V by that frequency)\n",
    );
    let mut line = |first: &str, cells: Vec<String>| {
        out += &format!("   {first:<4}{}", cells.concat());
        out.push('\n');
    };
    line("", shown.iter().map(|(n, _)| format!("{n:>20}")).collect());
    let over = |s: &Option<_>| {
        let s: &Option<volar_dyn::names::ModeShape> = s;
        let name = s.as_ref().map_or("-", |s| state_name(s.reference));
        format!("{name:>20}")
    };
    line("over", shown.iter().map(|(_, s)| over(s)).collect());
    for (name, j) in STATE_NAMES {
        let cell = |shape: &Option<volar_dyn::names::ModeShape>| {
            let Some(s) = shape else {
                return format!("{:>12}{:>8}", "-", "-");
            };
            let size = s.amplitude(j);
            if stands_still(s, j) {
                return format!("{:>12}{:>8}", "0", "-");
            }
            let phase = format!("{:.1}", s.phase_degrees(j));
            let phase = match phase.as_str() {
                "-180.0" => "180.0",
                "-0.0" => "0.0",
                p => p,
            };
            format!("{size:>12.4e}{phase:>8}")
        };
        line(name, shown.iter().map(|(_, s)| cell(s)).collect());
    }
    for ((_, info), (label, _)) in modes
        .iter()
        .zip(infos)
        .filter(|(m, _)| m.value.im >= 0.0)
        .zip(&shown)
        .filter(|(_, (_, s))| s.is_none())
    {
        use volar_dyn::ModeName as M;
        let angle = match info.name {
            M::ShortPeriod | M::Phugoid => "pitch",
            _ => "bank",
        };
        out += &format!("   {label}: its {angle} angle does not move, so it has no shape\n");
    }
    out
}

/// A mode and its info without the rate terms, if there is one (T2753).
pub type ModeBefore = Option<(Mode, volar_dyn::names::ModeInfo)>;

/// T2753: `volar modes --rate-terms`: for each of `modes` the same mode, with
/// its info, of the case's system before the rate terms went in: the one of
/// its name and of the same sign of the imaginary part, in the same place
/// among those in [`order`]. A pair that stopped or began to oscillate has
/// the other kind's, by name alone, and a name that is not there `None`.
/// `None` in all for a case without rate terms.
#[must_use]
pub fn without_rate_terms(cs: &CaseSystem, modes: &[Mode]) -> Option<Vec<ModeBefore>> {
    let a = &cs.without_rate_terms.as_ref()?.a;
    let (vee, i) = (cs.parval[ip::VEE], &cs.inputs);
    let mut before = eigenmodes(a, vee, i.bref, i.unitl).unwrap_or_default();
    before.sort_by(|a, b| order(&a.value, &b.value));
    let (now, then) = (mode_infos(modes, vee), mode_infos(&before, vee));
    let named = |infos: &[volar_dyn::names::ModeInfo], name| -> Vec<usize> {
        let of_name = infos.iter().enumerate().filter(|(_, i)| i.name == name);
        of_name.map(|(j, _)| j).collect()
    };
    let sign = |m: &Mode| m.value.im.partial_cmp(&0.0);
    let same = |k: usize| {
        let mut ours = named(&now, now[k].name);
        ours.sort_by(|&i, &j| order(&modes[i].value, &modes[j].value));
        let all = named(&then, now[k].name);
        let mut theirs = all.clone();
        theirs.retain(|&j| sign(&before[j]) == sign(&modes[k]));
        if theirs.is_empty() {
            theirs = all;
        } else {
            ours.retain(|&j| sign(&modes[j]) == sign(&modes[k]));
        }
        let j = theirs.get(ours.iter().position(|&j| j == k)?)?;
        Some((before[*j].clone(), then[*j]))
    };
    Some((0..modes.len()).map(same).collect())
}

/// T2753: under the mode table, what the rate terms moved: each named mode's
/// real part (1/s) and an oscillation's damping ratio, without them and with
/// them, a conjugate pair in one line.
#[must_use]
pub fn rate_terms_text(
    modes: &[Mode],
    infos: &[volar_dyn::names::ModeInfo],
    before: &[ModeBefore],
) -> String {
    let mut out = format!(
        "   {:<13}{:>12}{:>12}{:>16}{:>10}\n",
        "rate terms", "real before", "after", "damping before", "after"
    );
    for ((m, i), b) in modes.iter().zip(infos).zip(before) {
        if m.value.im < 0.0 {
            continue;
        }
        let ratio = |i: &volar_dyn::names::ModeInfo| match i.period {
            Some(_) => format!("{:.4}", i.damping_ratio),
            None => "-".to_string(),
        };
        let (real, damping) = b.as_ref().map_or_else(
            || ("-".to_string(), "-".to_string()),
            |(m, i)| (format!("{:.4e}", m.value.re), ratio(i)),
        );
        out.push_str(&format!(
            "   {:<13}{real:>12}{:>12.4e}{damping:>16}{:>10}\n",
            i.name.label(),
            m.value.re,
            ratio(i)
        ));
    }
    out
}

/// `volar modes --cg-margin` (T2817): how far aft a case's CG can move
/// before the number of its unstable modes changes
/// ([`volar_dyn::eigen::cg_margin`]), looked for every fortieth of `CREF`
/// up to one. `None` when it doesn't change.
///
/// # Errors
/// Why a state has no modes, as one line.
pub fn cg_margin(cs: &CaseSystem) -> Result<Option<volar_dyn::eigen::StabilityMargin>, String> {
    let cref = cs.inputs.cref;
    let offsets: Vec<f64> = (0..=40).map(|k| f64::from(k) * 0.025 * cref).collect();
    volar_dyn::eigen::cg_margin(&cs.inputs, &offsets).map_err(|e| e.to_string())
}

/// [`cg_margin`]'s answer as `--json`'s `cg_margin`: `null`, or `offset`
/// and `xcg` (the `.avl` file's length unit), `offset_cref` (over `CREF`),
/// `frequency` (rad/s, 0 for a real root), `destabilizing` and the `mode`
/// that turns there (T3833).
#[must_use]
pub fn cg_margin_json(cs: &CaseSystem, m: Option<volar_dyn::eigen::StabilityMargin>) -> Value {
    m.map_or(Value::Null, |m| {
        serde_json::json!({
            "offset": number(m.scale),
            "offset_cref": number(m.scale / cs.inputs.cref),
            "xcg": number(m.value),
            "frequency": number(m.frequency),
            "destabilizing": m.destabilizing,
            "mode": m.mode,
        })
    })
}

/// [`cg_margin`]'s answer as the line below `--table`'s table.
#[must_use]
pub fn cg_margin_text(cs: &CaseSystem, m: Option<volar_dyn::eigen::StabilityMargin>) -> String {
    let Some(m) = m else {
        return "   CG margin: no change in stability up to one Cref aft\n".into();
    };
    let past = match (m.mode, m.destabilizing) {
        (Some(mode), true) => format!("the {} is unstable", mode.label()),
        (Some(mode), false) => format!("the {} is stable", mode.label()),
        (None, more) => format!(
            "one {} {} is unstable",
            if more { "more" } else { "fewer" },
            if m.frequency == 0.0 {
                "mode"
            } else {
                "oscillation"
            }
        ),
    };
    format!(
        "   CG margin: {:.6} aft ({:.4} Cref), to Xcg = {:.6}; past it {past}\n",
        m.scale,
        m.scale / cs.inputs.cref,
        m.value,
    )
}

pub use volar_dyn::listing::margin_scales;

/// `volar modes --margins` below `--table`'s table:
/// [`volar_dyn::listing::margin_table`] over [`margin_scales`].
///
/// # Errors
/// Why a state has no modes, as one line.
pub fn margins_text(cs: &CaseSystem, range: (f64, f64)) -> Result<String, String> {
    volar_dyn::listing::margin_table(&cs.inputs, &margin_scales(range)).map_err(|e| e.to_string())
}

/// `--json`'s `margins`: [`volar_dyn::listing::margin_rows`] over
/// [`margin_scales`], an object of the CSV's columns per derivative, `null`
/// for its empty cells.
///
/// # Errors
/// Why a state has no modes, as one line.
pub fn margins_json(cs: &CaseSystem, range: (f64, f64)) -> Result<Value, String> {
    let rows = volar_dyn::listing::margin_rows(&cs.inputs, &margin_scales(range))
        .map_err(|e| e.to_string())?;
    let row = |r: &volar_dyn::listing::MarginRow| {
        let m = r.margin.as_ref();
        let of = |x: Option<f64>| x.map_or(Value::Null, number);
        let turns = |d: bool| if d { "unstable" } else { "stable" };
        serde_json::json!({
            "derivative": r.derivative,
            "value": number(r.value),
            "scale": of(m.map(|m| m.scale)),
            "at_value": of(m.map(|m| m.value)),
            "frequency": of(m.map(|m| m.frequency)),
            "turns": m.map(|m| turns(m.destabilizing)),
            "mode": m.and_then(|m| m.mode),
            "stop_scale": of(r.stop),
        })
    };
    Ok(rows.iter().map(row).collect())
}

/// `--json`'s `modes` of a case whose sorted `modes` the binary has
/// computed: [`modes_json`] with each option's keys (`condition` from
/// `kappas`, `mass_sensitivities`, `level` and the short period's `cap`,
/// `n_alpha` and `pair_level`). `Err` with the message when the mass
/// sensitivities can't be found (the case is then skipped).
///
/// # Errors
/// The mass sensitivities' refusal, as one line.
pub fn modes_value(
    cs: &CaseSystem,
    modes: &[Mode],
    kappas: Option<&[f64]>,
    o: &CaseOptions,
) -> Result<Value, String> {
    let mut v = modes_json(modes, cs.parval[ip::VEE]);
    let Some(list) = v.as_array_mut() else {
        return Ok(v);
    };
    if let Some(c) = kappas {
        for (m, kappa) in list.iter_mut().zip(c) {
            m["condition"] = number(*kappa);
        }
    }
    if o.shapes {
        let vee = cs.parval[ip::VEE];
        for (m, (mode, info)) in list
            .iter_mut()
            .zip(modes.iter().zip(&mode_infos(modes, vee)))
        {
            m["shape"] = shape_json(mode, info, vee);
        }
    }
    if o.closed_forms {
        let ap = volar_dyn::approx::mode_approximations(&cs.system.a);
        let infos = mode_infos(modes, cs.parval[ip::VEE]);
        for (m, (mode, info)) in list.iter_mut().zip(modes.iter().zip(&infos)) {
            m["closed_form"] = closed_form_json(mode, info, &ap);
        }
    }
    // T2753: the same mode without the rate terms.
    for (m, b) in list
        .iter_mut()
        .zip(without_rate_terms(cs, modes).into_iter().flatten())
    {
        m["without_rate_terms"] = b.map_or(Value::Null, |(b, i)| {
            serde_json::json!({
                "re": number(b.value.re),
                "im": number(b.value.im),
                "natural_frequency": number(i.natural_frequency),
                "damping_ratio": number(i.damping_ratio),
            })
        });
    }
    // T1906: each mode's eigenvalue change per unit of each mass property.
    if o.mass_sensitivities {
        let table = volar_dyn::eigen::left_modes(&cs.system.a, modes)
            .map_err(|e| e.0)
            .and_then(|left| {
                volar_dyn::eigen::mass_sensitivities(&cs.inputs, modes, &left).map_err(|missing| {
                    let lines: Vec<&str> = missing.iter().map(|m| m.message().trim()).collect();
                    lines.join(" ")
                })
            })?;
        for (j, m) in list.iter_mut().enumerate() {
            let mut obj = serde_json::Map::new();
            for (p, row) in &table {
                obj.insert(
                    mass_key(*p).to_string(),
                    serde_json::json!({"re": number(row[j].re), "im": number(row[j].im)}),
                );
            }
            m["mass_sensitivities"] = Value::Object(obj);
        }
    }
    // T1613: each mode's level (and the short period's CAP, n/alpha and
    // pair level).
    if let Some(l) = o.levels {
        let infos = mode_infos(modes, cs.parval[ip::VEE]);
        let hq = Hq::of(&cs.inputs, l);
        for (m, info) in list.iter_mut().zip(&infos) {
            hq.add_json(m, info, &infos);
        }
    }
    Ok(v)
}

/// The key `zero` of a run case without density or gravity
/// ([`CaseSystem::zero`]), in `v`; none where it has both (T3568).
pub fn add_zero_json(v: &mut Value, zero: &[&str]) {
    if !zero.is_empty() {
        v["zero"] = zero.into();
    }
}

/// The key `odd_inertia` of a run case whose inertias no solid body has
/// ([`CaseSystem::inertia_note`]'s words), in `v` (T3937).
pub fn add_inertia_json(v: &mut Value, note: Option<String>) {
    if let Some(note) = note {
        v["odd_inertia"] = note.into();
    }
}

/// One case of `volar modes --json`'s `cases` from its trimmed system
/// (`case`, `state`, `eigenvalues` and `modes`; the binary adds the keys
/// of its polar options), for the reference span `bref` and the mass
/// file's `unitl`.
///
/// # Errors
/// Why the case has no modes (the eigenvalue solver's, the condition
/// numbers' or the mass sensitivities' message).
///
/// # Example
/// The plane sample's run case 1, solved as `volar modes` solves it (T2249):
/// ```
/// use volar_cli::dynamics::{Outcome, session_systems};
/// use volar_cli::modes_json::{CaseOptions, case_json, load_quiet};
/// let path = volar_testdata::workspace_root().join("reference/avl-3.52/runs/plane.avl");
/// let loaded = load_quiet(&path, "modes").unwrap();
/// let bref = volar_aero::references(&loaded.file.header).bref;
/// let (k, outcome) = session_systems(&loaded, &[1]).unwrap().remove(0);
/// assert_eq!(k, 1);
/// let Outcome::System(cs) = outcome else { panic!("case 1 has modes") };
/// let case = case_json(&cs, bref, loaded.length_unit(), &CaseOptions::default()).unwrap();
/// let values = case["eigenvalues"].as_array().unwrap();
/// assert!(!values.is_empty());
/// assert_eq!(values.len(), case["modes"].as_array().unwrap().len());
/// ```
pub fn case_json(cs: &CaseSystem, bref: f64, unitl: f64, o: &CaseOptions) -> Result<Value, String> {
    let vee = cs.parval[ip::VEE];
    let mut values = eigenvalues(&cs.system.a, vee, bref, unitl).map_err(|e| e.0)?;
    let mut modes = eigenmodes(&cs.system.a, vee, bref, unitl).map_err(|e| e.0)?;
    if o.eispack {
        values = rg_ordered(&cs.system.a, values, |v| (v.re, v.im));
        modes = rg_ordered(&cs.system.a, modes, |m| (m.value.re, m.value.im));
    } else {
        values.sort_by(order);
        modes.sort_by(|a, b| order(&a.value, &b.value));
    }
    let kappas = if o.conditions {
        Some(volar_dyn::eigen::condition_numbers(&cs.system.a, &modes).map_err(|e| e.0)?)
    } else {
        None
    };
    let infos = mode_infos(&modes, vee);
    let same = same_names(&modes, &infos, &cs.system.a);
    let limits = match o.closed_forms {
        true => closed_form_limits(&modes, &infos, cs.parval[ip::PHI]),
        false => Vec::new(),
    };
    let modes = modes_value(cs, &modes, kappas.as_deref(), o)?;
    let eig: Vec<Value> = values
        .iter()
        .map(|e| serde_json::json!({"re": number(e.re), "im": number(e.im)}))
        .collect();
    let mut out = serde_json::json!({
        "case": cs.case,
        "state": state_json(cs),
        "parameters": parameters_json(cs),
        "motion": motion_json(cs),
        "eigenvalues": eig,
        "modes": modes,
    });
    add_zero_json(&mut out, &cs.zero());
    add_inertia_json(&mut out, cs.inertia_note());
    add_same_names(&mut out, &same);
    add_closed_form_limits(&mut out, &limits);
    if o.cg_margin {
        out["cg_margin"] = cg_margin_json(cs, cg_margin(cs)?);
    }
    if let Some(range) = o.margins {
        out["margins"] = margins_json(cs, range)?;
    }
    Ok(out)
}

/// A case's `state`: the trimmed angles (degrees) and the run case's
/// velocity and mass, in its own units.
#[must_use]
pub fn state_json(cs: &CaseSystem) -> Value {
    serde_json::json!({
        "alpha": number(cs.alpha),
        "beta": number(cs.beta),
        "velocity": number(cs.parval[ip::VEE]),
        "mass": number(cs.parval[ip::MASS]),
    })
}

/// A case's `parameters` (T2845): the others AVL's root map lists above its
/// plot (avl.f's `LPPAR`, `PLTPAR`), after the trim: the lift coefficient,
/// the profile drag, the bank angle (degrees), the density, the turn radius
/// and the CG's x and z.
#[must_use]
pub fn parameters_json(cs: &CaseSystem) -> Value {
    serde_json::json!({
        "CL": number(cs.parval[ip::CL]),
        "CDo": number(cs.parval[ip::CD0]),
        "bank": number(cs.parval[ip::PHI]),
        "density": number(cs.parval[ip::RHO]),
        "turn_radius": number(cs.parval[ip::RAD]),
        "xcg": number(cs.parval[ip::XCG]),
        "zcg": number(cs.parval[ip::ZCG]),
    })
}

/// A case's `motion` (T1640): the steady motion its modes are about, which
/// AVL's mode animation adds them to (aplotmd.f `PLOTMD`): the bank,
/// elevation and heading (degrees), the body rates pb/2V, qc/2V and rb/2V
/// (geometry axes, `PARVAL(IPROTX..Z)`), the CG the airplane turns about, and
/// the lengths that scale them.
#[must_use]
pub fn motion_json(cs: &CaseSystem) -> Value {
    let at = |k: usize| number(cs.parval[k]);
    serde_json::json!({
        "attitude": [at(ip::PHI), at(ip::THE), at(ip::PSI)],
        "rates": [at(ip::ROTX), at(ip::ROTX + 1), at(ip::ROTX + 2)],
        "xyz_cg": [at(ip::XCG), at(ip::XCG + 1), at(ip::ZCG)],
        "Cref": number(cs.inputs.cref),
        "Bref": number(cs.inputs.bref),
        "Lunit": number(cs.inputs.unitl),
    })
}

/// The page that tells how to write a run file, for the messages that a
/// first model meets (T3553).
pub const RUN_PAGE: &str = "https://github.com/KAISHI0424/VOLAR/blob/main/docs/run-files.md";

/// What `volar COMMAND` says of a run file beside the model that can't be
/// read, with [`RUN_PAGE`].
#[must_use]
pub fn no_run_file(run_name: &str, command: &str) -> String {
    let need = run_need(command);
    format!("{run_name}: can't be read; {need}; how to write one: {RUN_PAGE}")
}

/// What a command says of a run file without a run case, with [`RUN_PAGE`].
#[must_use]
pub fn no_run_cases(run_name: &str) -> String {
    format!("{run_name} holds no run cases; how to write one: {RUN_PAGE}")
}

/// [`volar_geom::input::IdleControl::trim_reason`], with [`RUN_PAGE`] for a
/// run case that lacks a line (T3564).
#[must_use]
pub fn trim_reason(file: &volar_io::avl::AvlFile, icon: &[usize]) -> String {
    let mut why = volar_geom::input::IdleControl::trim_reason(file, icon);
    if icon.contains(&0) {
        why += &format!("; see {RUN_PAGE}");
    }
    why
}

/// [`volar_geom::input::held_twice`], with [`RUN_PAGE`]: what a command that
/// trims says of such a run case in place of a solution (T3570).
#[must_use]
pub fn held_twice(file: &volar_io::avl::AvlFile, icon: &[usize]) -> Option<String> {
    volar_geom::input::held_twice(file, icon).map(|why| format!("{why}; see {RUN_PAGE}"))
}

/// What `volar COMMAND` needs a run file for, as its message about one that
/// can't be read says it (T2728): the section polars' commands less than
/// the modes'.
fn run_need(command: &str) -> &'static str {
    match command {
        "polars" | "stall" => "the strips' Reynolds numbers need its run cases (velocity, density)",
        _ => "the eigenvalues need its run cases (mass, inertia, velocity)",
    }
}

/// The configuration at `path` loaded as `volar COMMAND -q` loads it (T2201):
/// the `.avl` file, its lattice, the `.run` file beside it (which must
/// hold run cases) and `UNITL`, without printing warnings.
///
/// # Errors
/// The file can't be read or loaded, or the `.run` file holds no cases.
pub fn load_quiet(
    path: &std::path::Path,
    command: &str,
) -> Result<crate::dynamics::Loaded, String> {
    use volar_io::case::{RunFile, companion_path};
    use volar_io::run::read::{RunGetError, RunTables, read_run_bytes};
    let name = path.display().to_string();
    let bytes = std::fs::read(path).map_err(|e| format!("can't read {name}: {e}"))?;
    let dir = path.parent().unwrap_or(std::path::Path::new(""));
    let latin1 = volar_io::text::decode(&bytes).latin1;
    let file = volar_geom::input::load_avl_bytes(&bytes, dir)
        .map_err(|e| format!("{name}: {}", e.message))?;
    let run_path = companion_path(path, "run");
    let run_name = run_path.display().to_string();
    let run_bytes = std::fs::read(&run_path).map_err(|_| no_run_file(&run_name, command))?;
    let controls = file.control_name_bytes();
    let mut tables = RunTables::zeroed(controls.len());
    let report = read_run_bytes(
        &run_bytes,
        &volar_io::run::names::RunNames::new(&controls),
        &mut tables,
    );
    if let Some(RunGetError::AvlCrash { line }) = report.error {
        return Err(format!(
            "{run_name}:{line}: error: a blank value or run-case index"
        ));
    }
    if tables.nrun == 0 || report.error.is_some() {
        return Err(no_run_cases(&run_name));
    }
    let mesh = volar_geom::mesh::Mesh::from_avl(&file, dir, latin1)
        .map_err(|e| format!("can't build the vortex lattice of {name}: {e}"))?;
    Ok(crate::dynamics::Loaded {
        file,
        mesh,
        run: RunFile::Read { tables, report },
        run_name,
        unitl: crate::dynamics::Loaded::unitl_for(path),
        designs: Vec::new(),
        forces: volar_aero::ForceOptions::default(),
    })
}

/// The run cases `case` names (from 1), or the message when one is past
/// the file's `n`.
pub fn wanted_cases(
    case: crate::cli::CaseArg,
    n: usize,
    run_name: &str,
) -> Result<Vec<usize>, String> {
    let wanted: Vec<usize> = match case {
        crate::cli::CaseArg::All => (1..=n).collect(),
        crate::cli::CaseArg::One(k) => vec![k],
        crate::cli::CaseArg::List(ks) => ks,
    };
    match wanted.iter().find(|&&k| k > n) {
        Some(k) => Err(format!(
            "{run_name} has {n} run case{}, not {k}",
            if n == 1 { "" } else { "s" }
        )),
        None => Ok(wanted),
    }
}

/// `volar modes FILE --json -q --case N`'s case objects for the `wanted`
/// run cases (from 1; T2241: every case when empty) of the configuration
/// at `path` (T2201), trimmed as
/// the session trims them: each `Ok` with [`case_json`]'s object, or `Err`
/// with why the case has no modes. Each wanted case comes back once, in
/// run-file order (T2253), as `volar modes --case 2,1,2` lists them.
///
/// # Errors
/// The configuration can't be loaded, or a case number is out of range.
///
/// # Example
/// The plane sample's run case 1 (T2248):
/// ```
/// use volar_cli::modes_json::{file_cases_json, CaseOptions};
/// let path = volar_testdata::workspace_root().join("reference/avl-3.52/runs/plane.avl");
/// let cases = file_cases_json(&path, &[1], &CaseOptions::default()).unwrap();
/// assert_eq!(cases.len(), 1);
/// let case = cases[0].as_ref().unwrap();
/// assert_eq!(case["case"], 1);
/// let modes = case["modes"].as_array().unwrap();
/// assert!(!modes.is_empty());
/// assert!(modes.iter().any(|m| m["name"] == "short_period"));
///
/// // Repeats and order don't matter: each case once, in run-file order.
/// let bd = volar_testdata::workspace_root().join("reference/avl-3.52/runs/bd.avl");
/// let cases = file_cases_json(&bd, &[2, 1, 2], &CaseOptions::default()).unwrap();
/// let numbers: Vec<_> = cases.iter().map(|c| c.as_ref().unwrap()["case"].clone()).collect();
/// assert_eq!(numbers, [1, 2]);
/// ```
pub fn file_cases_json(
    path: &std::path::Path,
    wanted: &[usize],
    o: &CaseOptions,
) -> Result<Vec<Result<Value, String>>, String> {
    let cases = file_cases_json_with(path, wanted, o, &CaseSetup::default())?;
    Ok(cases.into_iter().map(|c| c.map(|(v, _)| v)).collect())
}

/// How [`file_cases_json_with`] trims each case and builds its system.
#[derive(Debug, Clone, Default)]
pub struct CaseSetup {
    /// The side file of section polars (T2672).
    pub polars: Option<std::path::PathBuf>,
    /// With `polars`: their tables read with the Karman-Tsien rule
    /// (`--karman-tsien`, T2705), the critical Mach numbers at this
    /// technology factor.
    pub karman_tsien: Option<f64>,
    /// With `polars`: Lock's wave drag with this technology factor
    /// (`--wave-drag`, T2988).
    pub wave_drag: Option<f64>,
    /// The targets of `volar modes --cl` and `--velocity` (T2679).
    pub targets: crate::trim_edit::TrimTargets,
    /// The controls trimmed to zero moment (T2682), as
    /// [`crate::trim_edit::resolve_zero_moments`] takes them.
    pub zero_moments: Vec<(volar_io::run::tables::Constraint, String, &'static str)>,
    /// Design variables' values by name (`--design`, T2986), zero for the
    /// rest; the object then has them all, `designs`.
    pub designs: Vec<(String, f64)>,
    /// OPER's force options (T3177); the object then has `force_options`.
    pub forces: volar_aero::ForceOptions,
    /// Etkin's approximate expressions (`--approximate`, T2685).
    pub approximate: bool,
    /// The alpha-dot and beta-dot terms (`--rate-terms`, T2685) with these
    /// wake lags; not with `polars`.
    pub rate_terms: Option<crate::dynamics::LagModel>,
    /// The air's apparent inertia about each case's CG
    /// (`--apparent-about-cg`, T2822); not with `approximate`.
    pub apparent_about_cg: bool,
    /// Each case from a session of its own (`--fresh`, T3168); `polars`
    /// always are, so not with them.
    pub fresh: bool,
    /// The object also holds the system built, `matrices` (`--system`,
    /// T2768; [`matrices_json`]).
    pub matrices: bool,
}

/// [`file_cases_json`] with the section polars of `setup`
/// (T2672), each case trimmed as `volar modes --polars` trims it. The
/// object then also holds `clamped`, `re_range` and `re_range_at` as the
/// program gives them, and `swept` (the program's own is at its top); the
/// texts beside it name the strips read past a table's edge at the trimmed
/// state ([`crate::strip_polars::clamp_note`]), if there are any. With the
/// Karman-Tsien rule the object also has `karman_tsien`,
/// `critical_mach_strips` and `near_critical_strips`, and the texts those of
/// [`crate::critical::critical_notes`]; with Lock's wave drag its factor
/// `wave_drag` and its share of CD, `cdw`.
/// Each case is first edited for `setup`'s targets, as `volar modes --cl` and
/// `--velocity` edit it, and its controls named there trimmed to zero moment.
///
/// # Errors
/// As [`file_cases_json`], and when the side file is refused, a control or
/// a lagged surface is not there, or `setup` has both polars and one of the
/// options that need AVL's own trim.
#[allow(clippy::type_complexity)]
pub fn file_cases_json_with(
    path: &std::path::Path,
    wanted: &[usize],
    o: &CaseOptions,
    setup: &CaseSetup,
) -> Result<Vec<Result<(Value, Vec<String>), String>>, String> {
    let (files, outcomes) = file_outcomes(path, wanted, o.cg_margin, setup)?;
    let loaded = &files.loaded;
    let refs = volar_aero::references(&loaded.file.header);
    Ok(outcomes
        .into_iter()
        .map(|(k, outcome)| match outcome {
            crate::dynamics::Outcome::System(cs) => {
                let mut v = case_json(&cs, refs.bref, loaded.length_unit(), o)
                    .map_err(|e| format!("run case {k} of {}: {e}", loaded.run_name))?;
                if !setup.designs.is_empty() {
                    v["designs"] = loaded.designs_json();
                }
                crate::force_options::add_json(&mut v, setup.forces);
                if setup.matrices {
                    v["matrices"] = matrices_json(&cs.system, &loaded.file.control_names());
                }
                let polars = files.add_polars_json(path, &cs, setup, &mut v)?;
                Ok((v, case_notes(&cs, loaded).chain(polars).collect()))
            }
            crate::dynamics::Outcome::Skipped(lines) => Err(lines.join("\n")),
        })
        .collect())
}

/// One case of [`file_cases_json_with`] as its system itself.
#[derive(Debug, Clone)]
pub struct FileCase {
    /// The case's state, the inputs of its system and the system.
    pub case: Box<crate::dynamics::CaseSystem>,
    /// The controls' names, the columns of the system's `b`.
    pub controls: Vec<String>,
    /// The `.run` file's name for the messages.
    pub run_name: String,
    /// The configuration's title.
    pub title: String,
    /// The texts beside the JSON of [`file_cases_json_with`].
    pub notes: Vec<String>,
}

/// Run case `case` (from 1) of the configuration at `path`, trimmed and built
/// as [`file_cases_json_with`] does it (T3036).
///
/// # Errors
/// As [`file_cases_json_with`], and when the case gets no system.
pub fn file_case_system(
    path: &std::path::Path,
    case: usize,
    setup: &CaseSetup,
) -> Result<FileCase, String> {
    file_case(path, case, setup).map(|(_, built)| built)
}

/// The locus of [`file_case_system`]'s case over the speeds of `swept`, each
/// row trimmed again with `setup`'s section polars (`volar locus
/// --trim-each`, T3165): the case, the rows and each row's own case.
///
/// # Errors
/// As [`file_case_system`] and [`crate::locus_rows::trimmed_locus_rows`], and
/// when `setup` has no polars.
#[allow(clippy::type_complexity)]
pub fn file_trimmed_locus(
    path: &std::path::Path,
    case: usize,
    setup: &CaseSetup,
    swept: &crate::locus_rows::Swept,
) -> Result<(FileCase, Vec<volar_dyn::locus::LocusRow>, Vec<CaseSystem>), String> {
    let (files, built) = file_case(path, case, setup)?;
    let Some(p) = &files.polars else {
        return Err("trimming each row again needs section polars".into());
    };
    let polars = (&p.span, p.scales);
    let (rows, trims) =
        crate::locus_rows::trimmed_locus_rows(&files.loaded, &built.case, swept, polars)?;
    Ok((built, rows, trims))
}

/// The locus of a sweep that trims each of its rows again: the case the
/// configuration's files have, the rows and each row's own case.
#[derive(Debug, Clone)]
pub struct TrimmedLocus {
    /// The run case as [`file_case_system`] gives it.
    pub case: FileCase,
    /// The rows ([`crate::locus_rows::cg_locus_rows`]).
    pub rows: Vec<volar_dyn::locus::LocusRow>,
    /// Each row's case.
    pub trimmed: Vec<CaseSystem>,
    /// Where the modes turn unstable or stable, if asked for
    /// ([`crate::locus_rows::cg_crossings`]).
    pub crossings: Option<Vec<volar_dyn::locus::LocusCrossing>>,
    /// And where an oscillation parts or two modes join
    /// ([`crate::locus_rows::cg_meetings`]).
    pub meetings: Option<Vec<volar_dyn::meetings::LocusMeeting>>,
    /// And where they change their level, if both are asked for
    /// ([`crate::locus_rows::cg_level_changes`]).
    pub level_changes: Option<Vec<volar_dyn::locus_levels::LevelChange>>,
}

/// The locus of [`file_case_system`]'s case over the places `places` of the
/// center of gravity (`volar locus --cg`, T3305), each row trimmed again there,
/// with `approximate` by Etkin's expressions, and with `crossings` where its
/// modes turn unstable or stable, and part or join (T3773); then with `levels` (T3339) where they change
/// their level too.
///
/// # Errors
/// As [`file_case_system`] and [`crate::locus_rows::cg_locus_rows`].
pub fn file_cg_locus(
    path: &std::path::Path,
    case: usize,
    setup: &CaseSetup,
    places: &[f64],
    (approximate, crossings, levels): (bool, bool, Option<crate::cli::Levels>),
) -> Result<TrimmedLocus, String> {
    let (files, built) = file_case(path, case, setup)?;
    let l = &files.loaded;
    let polars = files.polars.as_ref().map(|p| (&p.span, p.scales));
    let lag = setup.rate_terms.as_ref();
    let along_x = crate::dynamics::LagModel::X;
    let system = (approximate, lag.is_some(), lag.unwrap_or(&along_x));
    let (rows, trimmed) = crate::locus_rows::cg_locus_rows(l, case, places, system, polars)?;
    let found = crossings
        .then(|| crate::locus_rows::cg_crossings(l, case, (places, &trimmed), system, polars));
    let rows_of = (places, &trimmed[..]);
    let meetings =
        crossings.then(|| crate::locus_rows::cg_meetings(l, case, rows_of, system, polars));
    let changes = levels
        .filter(|_| crossings)
        .map(|of| crate::locus_rows::cg_level_changes(l, case, rows_of, system, polars, of));
    Ok(TrimmedLocus {
        crossings: found.transpose()?,
        meetings: meetings.transpose()?,
        level_changes: changes.transpose()?,
        case: built,
        rows,
        trimmed,
    })
}

/// What Python's functions say of a run case's own numbers:
/// [`crate::dynamics::CaseSystem::notes`] and (T3939) that its center of
/// gravity lies far outside the airplane, which the commands say of the `.run`
/// file, (T3967) that a wing's panels stand in different components, and
/// (T4059) that `Sref` or `Bref` belongs to half the wing or to other units.
fn case_notes(
    cs: &crate::dynamics::CaseSystem,
    loaded: &crate::dynamics::Loaded,
) -> impl Iterator<Item = String> {
    let names = ["X_cg", "Y_cg", "Z_cg"];
    let place = std::array::from_fn(|k| Some((names[k], cs.parval[ip::XCG + k], "")));
    let far = volar_geom::far_center::far_center(&loaded.file, place);
    let splits = (loaded.mesh).split_wings(loaded.file.header.core_used());
    let splits: Vec<String> = splits.iter().map(ToString::to_string).collect();
    let sizes = volar_geom::reference_size::ReferenceDoubt::of_size(&loaded.file);
    let sizes: Vec<String> = sizes.iter().map(ToString::to_string).collect();
    (cs.notes().into_iter().chain(far))
        .chain(splits)
        .chain(sizes)
}

/// [`file_case_system`]'s case with the configuration it is of.
fn file_case(
    path: &std::path::Path,
    case: usize,
    setup: &CaseSetup,
) -> Result<(CaseFiles, FileCase), String> {
    let (files, outcomes) = file_outcomes(path, &[case], false, setup)?;
    match outcomes.into_iter().next() {
        Some((_, crate::dynamics::Outcome::System(cs))) => {
            let names = files.loaded.file.control_names();
            let built = FileCase {
                notes: {
                    let polars =
                        files.add_polars_json(path, &cs, setup, &mut serde_json::json!({}))?;
                    case_notes(&cs, &files.loaded).chain(polars).collect()
                },
                case: cs,
                controls: names.iter().map(ToString::to_string).collect(),
                run_name: files.loaded.run_name.clone(),
                title: files.loaded.file.header.title.clone(),
            };
            Ok((files, built))
        }
        Some((_, crate::dynamics::Outcome::Skipped(lines))) => Err(lines.join("\n")),
        None => Err(format!("run case {case} got no system")),
    }
}

/// The configuration behind [`file_outcomes`]' cases.
struct CaseFiles {
    loaded: crate::dynamics::Loaded,
    polars: Option<crate::strip_polars::Polars>,
}

impl CaseFiles {
    /// Adds to `v` what the section polars say of the trimmed state `cs`, and
    /// returns the warnings about them (both empty without polars).
    fn add_polars_json(
        &self,
        path: &std::path::Path,
        cs: &CaseSystem,
        setup: &CaseSetup,
        v: &mut Value,
    ) -> Result<Vec<String>, String> {
        use crate::strip_polars::{add_state_json, clamp_note};
        let mut notes = Vec::new();
        if let (Some(p), Some(clamps)) = (&self.polars, &cs.clamped) {
            add_state_json(v, clamps, &cs.re_range);
            v["swept"] = Value::Bool(p.swept);
            if !clamps.is_empty() {
                notes.push(clamp_note(clamps));
            }
        }
        let files = (&self.loaded.file, &self.loaded.mesh, path);
        if let Some(kappa) = setup.karman_tsien
            && let Some((critical, mach)) = crate::critical::case_criticals(files, cs, kappa)?
        {
            let (past, near) = crate::critical::critical_bands(&critical, mach);
            v["karman_tsien"] = Value::Bool(true);
            v["critical_mach_strips"] = past.into();
            v["near_critical_strips"] = near.into();
            notes.extend(crate::critical::critical_notes(&critical, mach));
        }
        if let (Some(kappa), Some(cdw)) = (setup.wave_drag, cs.cdw) {
            v["wave_drag"] = kappa.into();
            v["cdw"] = cdw.into();
        }
        Ok(notes)
    }
}

/// The outcome of each case of `wanted` (from 1; every one when it is empty)
/// of the configuration at `path`, trimmed as `setup` says.
#[allow(clippy::type_complexity)]
fn file_outcomes(
    path: &std::path::Path,
    wanted: &[usize],
    cg_margin: bool,
    setup: &CaseSetup,
) -> Result<(CaseFiles, Vec<(usize, crate::dynamics::Outcome)>), String> {
    use crate::dynamics::{LagModel, fresh_systems_model, session_systems_model};
    use crate::strip_polars::read_polars;
    if setup.polars.is_none() && setup.karman_tsien.is_some() {
        return Err("the Karman-Tsien rule needs section polars".to_string());
    }
    if setup.polars.is_none() && setup.wave_drag.is_some() {
        return Err("the wave drag needs section polars".to_string());
    }
    if setup.polars.is_some() && (setup.approximate || setup.rate_terms.is_some()) {
        return Err("section polars can't go with approximate or rate terms".to_string());
    }
    if setup.polars.is_some() && setup.fresh {
        return Err("fresh can't go with section polars, which always are".to_string());
    }
    if setup.apparent_about_cg && (setup.approximate || cg_margin) {
        return Err(
            "the apparent inertia about the CG can't go with approximate or the CG margin"
                .to_string(),
        );
    }
    let mut loaded = load_quiet(path, "modes")?;
    // T2239: the run file's cases only, as `volar modes` refuses others.
    let n = match &loaded.run {
        volar_io::case::RunFile::Read { tables, .. } => tables.nrun,
        _ => 0,
    };
    if wanted.contains(&0) {
        // T2254: the words `volar modes --case 1,0` refuses it with.
        return Err("\"0\" is not a run case number: must be a whole number from 1 up".to_string());
    }
    // T2241: no case named: all of them.
    let asked = if wanted.is_empty() {
        crate::cli::CaseArg::All
    } else {
        crate::cli::CaseArg::List(wanted.to_vec())
    };
    let wanted = wanted_cases(asked, n, &loaded.run_name)?;
    let wanted = wanted.as_slice();
    let mut targets = setup.targets.clone();
    targets
        .moment_zero
        .extend(crate::trim_edit::resolve_zero_moments(
            &setup.zero_moments,
            &targets.controls,
            &loaded.file.control_names(),
            &path.display().to_string(),
        )?);
    crate::trim_edit::edit_loaded(&mut loaded, path, wanted, &targets);
    let name = path.display().to_string();
    loaded.designs =
        crate::names::design_values(&name, &loaded.file.design_names(), &setup.designs)
            .map_err(|(_, _, why)| why)?;
    loaded.forces = setup.forces;
    let mut polars = setup
        .polars
        .as_deref()
        .map(|side| read_polars(side, &loaded.file, path).map(|p| p.with_mesh(&loaded.mesh)))
        .transpose()?;
    if let Some(p) = &mut polars {
        p.span.karman_tsien = setup.karman_tsien.is_some();
        if let Some(kappa) = setup.wave_drag {
            let dir = path.parent().unwrap_or(std::path::Path::new(""));
            let wave = volar_aero::polar::WaveDrag::new(&loaded.file, &loaded.mesh, dir, kappa);
            p.span.wave_drag = Some(wave.map_err(|e| format!("wave drag: {e}"))?);
        }
    }
    let outcomes = match &polars {
        Some(p) => crate::dynamics::polar_systems(&loaded, wanted, (&p.span, p.scales))?,
        None => {
            if let Some(LagModel::Named(names)) = &setup.rate_terms {
                crate::names::lag_pairs(&path.display().to_string(), &loaded.mesh, names)
                    .map_err(|e| format!("lag_pairs: {e}"))?;
            }
            let lag = setup.rate_terms.clone().unwrap_or_default();
            let rate_terms = setup.rate_terms.is_some();
            let systems = if setup.fresh {
                fresh_systems_model
            } else {
                session_systems_model
            };
            systems(&loaded, wanted, setup.approximate, rate_terms, &lag)?
        }
    };
    let outcomes = if setup.apparent_about_cg {
        crate::dynamics::apparent_about_cg(&loaded, outcomes)
    } else {
        outcomes
    };
    Ok((CaseFiles { loaded, polars }, outcomes))
}
