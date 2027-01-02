//! `volar stall` (T2712): an alpha sweep with every strip decambered onto its
//! section polar (`volar_aero::decamber::stall_sweep`), the wing's largest
//! lift and where stall starts (`volar_aero::decamber::stall_onset`), as CSV,
//! as JSON and as lines for stderr. With its roll damping and the controls'
//! rolling moments at every angle on request (T3010), and the roll rate a
//! dropped wing settles at (T3382).

use std::fmt::Write as _;

use rayon::prelude::*;
use serde_json::{Value, json};
use volar_aero::autorotation::{
    Autorotation, AutorotationSearch, autorotation, autorotation_beyond, roll_damping,
};
use volar_aero::compress::{StripCritical, strip_critical_rows};
use volar_aero::decamber::{
    DecamberError, DecamberOptions, Decambered, HeldMoment, OwnSpeed, STALL_DROP, StallOnset,
    StallSweep, StateDerivative, StateVariable, StripCamber, StripSection, flapped_derivative,
    other_deflections, stall_margins, stall_margins_down, stall_onset, stall_onset_down,
    stall_sweep, stall_sweep_flown, stall_sweep_held, state_derivative, strip_deflection,
};
use volar_aero::polar::{SpanPolars, StripWeight, strip_weights};
use volar_aero::side_flaps::{SideFlap, TURNED, WITHOUT_FLAP_TABLE};
use volar_aero::strip_sections::StripSections;
use volar_aero::{OperatingPoint, Prepared};
use volar_geom::mesh::Mesh;
use volar_io::avl::AvlFile;

use crate::decambered::{
    airplane_drag, airplane_lift, flap_table, lattice_moments, pitch_on_sections, polars_of_strips,
    strip_drag, strip_induced_drag, strips,
};
use crate::modes_json::number;
use crate::stall_at_cl::{AtLift, CarriedAt, between, search};
use crate::stall_at_speed::AtSpeed;
use crate::stall_yaw::{SpinYaw, YawState, rolling_yaw};
use crate::strip_polars::strip_runs;

/// The onset angle is found to this many degrees.
pub const ONSET_TOLERANCE: f64 = 0.01;

/// `--refine` (T3487): so many angles to a degree about the largest lift.
pub const REFINED_PER_DEGREE: f64 = 20.0;

/// `--refine` with stops (T3491): so many angles to a degree between the last
/// one that the control holds and the next, where it reaches a stop.
pub const STOPS_PER_DEGREE: f64 = 100.0;

/// The largest lift, or the first peak where there is one, in steps of 0.05
/// degrees (T3487): [`StallTable::fine_angles`] solved as a sweep of their own.
/// Or the largest one that a control holds between its stops (T3491), or the
/// least one of a wing that stalls upside down (T3560).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Refined {
    /// The largest `CL` of these states, or the least, and its angle (radians).
    pub cl: (f64, f64),
    /// Which of the table's it is: `"CLmax"`, `"first_peak"`
    /// ([`StallTable::first_peak`]) or `"CLmin"` ([`StallTable::clmin`]).
    pub of: &'static str,
    /// The deflection (degrees) there of the control that holds the moment.
    pub trim: Option<f64>,
    /// The first and the last of the angles (radians).
    pub range: (f64, f64),
    /// Whether a strip is stalled at the first of them already (T3490): these
    /// states then depend on it, and a larger lift may come before it.
    pub stalled: bool,
}

/// The end of a refined number's line where strips are stalled at the first of
/// its angles ([`Refined::stalled`]).
const LATE: &str = " (strips are stalled at the first of these already: give smaller angles too)";

impl Refined {
    /// The end of its line on stderr where [`Self::stalled`].
    fn late(&self) -> &'static str {
        if self.stalled {
            match self.of {
                "CLmin" => {
                    " (strips are stalled at the first of these already: give larger angles too)"
                }
                _ => LATE,
            }
        } else {
            ""
        }
    }

    /// Its JSON, angles in degrees.
    fn json(&self) -> Value {
        let mut v = json!({
            "of": self.of,
            "CL": number(self.cl.0),
            "alpha": number(self.cl.1.to_degrees()),
            "from": number(self.range.0.to_degrees()),
            "to": number(self.range.1.to_degrees()),
        });
        if let Some(trim) = self.trim {
            v["trim"] = number(trim);
        }
        if self.stalled {
            v["from_stalled"] = json!(true);
        }
        v
    }
}

impl RefinedGlide {
    /// Its JSON, angles in degrees.
    fn json(&self) -> Value {
        let mut v = json!({
            "CL/CD": number(self.best.0),
            "alpha": number(self.best.1.to_degrees()),
            "from": number(self.range.0.to_degrees()),
            "to": number(self.range.1.to_degrees()),
        });
        if let Some(trim) = self.trim {
            v["trim"] = number(trim);
        }
        if self.stalled {
            v["from_stalled"] = json!(true);
        }
        v
    }
}

/// What [`StallTable::least_sink`] finds.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LeastSink {
    /// The index of its state.
    pub state: usize,
    /// Its `CL/CD`.
    pub glide: f64,
    /// Its speed and how fast it sinks ([`StallTable::glide_speed`]).
    pub speed: f64,
    /// How fast it sinks.
    pub sink: f64,
    /// Which end of the angles given it is at, as [`StallTable::best_glide`]
    /// says it.
    pub end: Option<&'static str>,
}

/// The best glide in steps of 0.05 degrees (T3735),
/// [`StallTable::fine_angles_glide`] solved as a sweep of their own, or the
/// one that sinks the least (T3989), of [`StallTable::fine_angles_sink`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RefinedGlide {
    /// The `CL / (CDvis + CDind)` of that state, the largest or the one of the
    /// least sink rate, and its angle (radians).
    pub best: (f64, f64),
    /// The lift coefficient there.
    pub cl: f64,
    /// The deflection (degrees) there of the control that holds the moment.
    pub trim: Option<f64>,
    /// The first and the last of the angles (radians).
    pub range: (f64, f64),
    /// As [`Refined::stalled`].
    pub stalled: bool,
}

/// The table's columns.
pub const HEADER: &str = "alpha,CL,CL_lattice,CDvis,Cm,stalled,on_branch,message";

/// The roll damping's column with `--damping` (T3010); one [`control_column`]
/// per control follows it.
pub const DAMPING: &str = "Clp";

/// The column of the rolling moment per degree of the control `name`.
#[must_use]
pub fn control_column(name: &str) -> String {
    format!("Cl_d({name})")
}

/// The yawing moment's column with `--damping` (T3703), after the rolling
/// moment's; one [`yaw_column`] per control follows it.
pub const YAW: &str = "Cnp";

/// The two moments' columns of the yaw rate with `--damping` (T3706), after
/// the controls'.
pub const YAW_RATE: [&str; 2] = ["Clr", "Cnr"];

/// The column of the yawing moment per degree of the control `name`.
#[must_use]
pub fn yaw_column(name: &str) -> String {
    format!("Cn_d({name})")
}

/// Where a number at `end` ([`StallTable::end_of`]) of the angles given may be
/// better.
fn beyond(end: &str) -> &'static str {
    match end {
        "least" => "below it",
        "largest" => "past it",
        _ => "at another",
    }
}

/// The column with `--induced-drag` (T3726), after that of [`trim_column`].
pub const INDUCED: &str = "CDind";

/// The columns with `--speed-polar` (T3985), after [`INDUCED`]: the speed of the
/// steady glide at each angle and how fast it sinks.
pub const SPEED_POLAR: [&str; 2] = ["speed", "sink"];

/// The column with `--own-speed` (T4005), after those: the speed that the
/// state's polars are read at.
pub const OWN_SPEED: &str = "own_speed";

/// The columns with `--autorotation` (T3382), before the message: for the
/// right wing dropped and then the left, the steady `p'b/2V` and the one from
/// which the roll drives itself.
pub const AUTOROTATION: &str = "p'b/2V_right,from_right,p'b/2V_left,from_left";

/// The columns after [`AUTOROTATION`]'s (T3705): the yawing moment of the wing
/// in each of the two rolls ([`rolling_yaw`]).
pub const SPIN_YAW: [&str; 2] = ["Cn_right", "Cn_left"];

/// The column with `--cm-zero` (T3448), before the others that may precede the
/// message: the deflection (degrees) of the control `name` at each angle, named
/// as a sweep's.
#[must_use]
pub fn trim_column(name: &str) -> String {
    format!("trim({name})")
}

/// What a table has at every angle besides the lift curve.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct StallWanted<'a> {
    /// The induced drag of the strips' lift (T3726).
    pub induced: bool,
    /// With [`Self::induced`] the drag coefficient, on `Sref`, of what has no
    /// strips, which the best glide counts too (T3972).
    pub other_drag: Option<f64>,
    /// With [`Self::induced`] the speed at which a lift coefficient of 1
    /// carries the weight ([`crate::stall_at_speed::unit_lift_speed`]).
    pub unit_lift_speed: Option<f64>,
    /// Every state's polars at the speed that the airplane flies at there
    /// ([`glide_speed`], T4005) instead of the run case's, which this is; with
    /// [`Self::unit_lift_speed`], in its units. The Reynolds numbers are that
    /// speed's, and so is the Mach number where the polars are given at several
    /// (T4011); the lattice keeps the state's.
    pub own_speed: Option<f64>,
    /// The roll damping and the controls' rolling moments (T3010).
    pub damping: bool,
    /// The steady roll rates a dropped wing settles at (T3382).
    pub autorotation: bool,
    /// With [`Self::autorotation`] also the faster rates past the first one
    /// (T3511).
    pub faster_rolls: bool,
    /// The control (from 0) that holds the pitching moment at zero at every
    /// angle instead of staying at the state's deflection (T3448).
    pub cm_zero: Option<usize>,
    /// Its stops (degrees), the least and the largest deflection that it has
    /// (T3480).
    pub stops: Option<(f64, f64)>,
    /// With [`Self::cm_zero`] also another deflection that holds the moment
    /// with more lift (T3539).
    pub also_held: bool,
    /// The largest lift in steps of 0.05 degrees too (T3487), and with the
    /// stops the largest one between them (T3491).
    pub refine: bool,
    /// Lift coefficients whose angles are looked for between the angles given
    /// (T3749, T3753).
    pub at_cl: &'a [f64],
    /// Speeds, each with the lift coefficient of level flight there, whose
    /// angles are looked for too (T3788), on the polars at its own Reynolds
    /// numbers (T3808) and its own Mach number where they are given at several
    /// (T4017).
    pub at_speed: &'a [AtSpeed],
}

/// The speeds that the states' polars are read at ([`StallWanted::own_speed`],
/// T4005).
#[derive(Debug, Clone, PartialEq)]
pub struct OwnSpeeds {
    /// The run case's.
    pub velocity: f64,
    /// Each state's over it; `None` for a state that did not solve, or that
    /// does not lift and has the run case's.
    pub over: Vec<Option<f64>>,
}

impl OwnSpeeds {
    /// The speed at state `k`, in the run case's units.
    #[must_use]
    pub fn at(&self, k: usize) -> Option<f64> {
        self.over[k].map(|over| over * self.velocity)
    }
}

/// The speed of the steady glide of `CL/CD` `glide` at the lift coefficient
/// `cl`, and how fast it sinks (T3981), where a lift coefficient of 1 carries
/// the weight at `unit_lift_speed`.
#[must_use]
pub fn glide_speed(unit_lift_speed: f64, cl: f64, glide: f64) -> (f64, f64) {
    // The force on the weight's line over the lift, `1 / cos(path)`.
    let over = (1.0 + 1.0 / (glide * glide)).sqrt();
    let speed = unit_lift_speed / (cl * over).sqrt();
    (speed, speed / (glide * over))
}

/// How much slower or faster than the polars' speed a glide is flown before
/// [`other_speed_note`] says it: the Reynolds numbers differ as much.
const OTHER_SPEED: f64 = 1.5;

/// That the best glide or the least sink rate of a table of `tables` is flown
/// at another speed, by more than half, than the run case's `velocity`, at
/// whose Reynolds and Mach numbers the polars were read (T4009); `option`
/// names what reads them at each angle's own. `None` without a weight, with the
/// option, and for polars that no speed changes.
pub fn other_speed_note<'a>(
    tables: impl IntoIterator<Item = &'a StallTable>,
    velocity: f64,
    option: &str,
) -> Option<String> {
    let speeds = (tables.into_iter())
        .filter(|t| t.goes_with_speed && t.own_speeds.is_none())
        .flat_map(|t| {
            let best = t.best_glide().and_then(|(k, ..)| Some(t.flown(k)?.0));
            [best, t.least_sink().map(|least| least.speed)]
        });
    let speeds: Vec<f64> = speeds.flatten().collect();
    let other = |v: &f64| *v * OTHER_SPEED < velocity || *v > velocity * OTHER_SPEED;
    if !speeds.iter().any(other) {
        return None;
    }
    let least = speeds.iter().copied().fold(f64::INFINITY, f64::min);
    let most = speeds.iter().copied().fold(0.0, f64::max);
    let [from, to] = [least, most].map(volar_io::text::six_digits);
    let at = match from == to {
        true => from.to_string(),
        false => format!("{from} to {to}"),
    };
    Some(format!(
        "the polars are read at the run case's velocity {velocity}, but the best glide and the \
         least sink rate are flown at {at}: {option} reads them at each angle's own speed"
    ))
}

/// From which Mach number on [`own_mach_note`] is worth a word: the lift then
/// grows by more than 2 % over that of slow air, and how far a state's may be
/// off before it says so.
const COMPRESSIBLE: f64 = 0.2;
const OTHER_MACH: f64 = 0.05;

/// That the states of `tables` keep the run case's `mach`, where their own
/// speeds ([`StallWanted::own_speed`]) would have another (T4007), with that
/// of the slowest and the fastest: the same air, so as the speeds. Polars given
/// at several Mach numbers are read at those (T4011), so that the lattice alone
/// keeps it. `None` without such speeds, in slow air, and where the Mach numbers hardly differ.
pub fn own_mach_note<'a>(
    tables: impl IntoIterator<Item = &'a StallTable>,
    mach: f64,
) -> Option<String> {
    let own = tables.into_iter();
    let own = own.filter_map(|t| Some((t.own_speeds.as_ref()?, t.goes_with_mach)));
    let own: Vec<(&OwnSpeeds, bool)> = own.collect();
    let over = own.iter().flat_map(|(own, _)| own.over.iter().flatten());
    let over = over.copied();
    let over: Vec<f64> = over.collect();
    let least = mach * over.iter().copied().fold(f64::INFINITY, f64::min);
    let most = mach * over.iter().copied().fold(0.0, f64::max);
    let off = (mach - least).max(most - mach) > OTHER_MACH;
    (!over.is_empty() && mach.max(most) > COMPRESSIBLE && off).then(|| {
        let [from, to] = [least, most].map(|m| format!("{m:.2}"));
        let at = match from == to {
            true => from,
            false => format!("{from} to {to}"),
        };
        let (keeps, but) = match own.iter().any(|(_, mach)| *mach) {
            true => (
                "the lattice keeps",
                ": only the polars are read at each angle's own",
            ),
            false => ("every angle keeps", ""),
        };
        format!(
            "{keeps} the run case's Mach number {mach}, where the states' own speeds would be at \
             Mach {at}{but}"
        )
    })
}

/// The control that holds the pitching moment at zero over a sweep (T3448).
#[derive(Debug, Clone, PartialEq)]
pub struct Trimmed {
    /// Its name.
    pub control: String,
    /// Its deflection (degrees) at each state; `None` for a state that did not
    /// solve.
    pub deflections: Vec<Option<f64>>,
    /// Its stops (degrees), the least and the largest deflection that it has,
    /// where they are given (T3480).
    pub stops: Option<(f64, f64)>,
    /// With [`StallWanted::refine`] the largest lift between them in fine
    /// steps (T3491); `None` without stops, or where no state given is held
    /// between them and none passes them (T3497).
    pub refined: Option<Refined>,
    /// With [`StallWanted::also_held`] another deflection that holds the
    /// moment with more lift; `None` where none was found.
    pub other: Option<OtherHeld>,
}

/// A second deflection that holds the moment at the state with the largest
/// lift that the control holds, and with more lift ([`other_deflections`],
/// T3539).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct OtherHeld {
    /// The state, from 0.
    pub state: usize,
    /// The deflection, degrees.
    pub deflection: f64,
    /// The airplane's lift coefficient there.
    pub cl: f64,
}

/// [`OtherHeld`] is told of from this share more lift on.
const MORE_LIFT: f64 = 0.01;

/// What the control that holds the moment does between its stops (T3480).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WithinStops {
    /// The largest lift among the states that it holds between them, and its
    /// angle (radians).
    pub clmax: (f64, f64),
    /// The first and the last of the states (from 0) about that one, each
    /// beside the next, that it holds so.
    pub states: (usize, usize),
}

/// The rolling and the yawing moment's derivatives at a decambered state
/// (T3010, T3703), in AVL's stability axes, as `volar derivs` prints them.
#[derive(Debug, Clone, PartialEq)]
pub struct RollDerivatives {
    /// `Clp`: per unit `p'b/2V`, the roll rate about the stability axis.
    pub clp: f64,
    /// `Cl_d`: per degree of each control of [`RollTable::controls`].
    pub controls: Vec<f64>,
    /// `Cnp`: the yawing moment per unit `p'b/2V` ([`crate::stall_yaw`]).
    pub cnp: f64,
    /// `Cn_d`: the yawing moment per degree of each control.
    pub yaw: Vec<f64>,
    /// `Clr` and `Cnr` (T3706): both moments per unit `r'b/2V`, the yaw rate
    /// about the stability axis.
    pub yaw_rate: [f64; 2],
}

/// Where a rolling moment's derivative has the other sign than below stall
/// ([`StallTable::roll_reversals`], T3708).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RollReversal {
    /// The control's name; `None` for the roll damping.
    pub control: Option<String>,
    /// Whether it is that of a stall upside down (T3712): the angles below the
    /// unstalled one, and the largest instead of the least.
    pub down: bool,
    /// The state (from 0) of the least angle where it does.
    pub from: usize,
    /// At how many larger angles it does not.
    pub except: usize,
}

/// A control whose roll below stall is weaker than this part of the
/// strongest one's is no roll control: a rudder's changes sign without stall.
const ROLL_CONTROL: f64 = 0.1;

/// The rolling and the yawing moment's derivatives over a sweep.
#[derive(Debug, Clone)]
pub struct RollTable {
    /// The controls (from 0), each with a column.
    pub controls: Vec<usize>,
    /// Their names.
    pub names: Vec<String>,
    /// Each state's; `None` for a state that did not solve, or at a peak
    /// where the strips' equations have no slope.
    pub states: Vec<Option<RollDerivatives>>,
}

/// An alpha sweep past stall.
#[derive(Debug, Clone)]
pub struct StallTable {
    /// Each strip's section polar; `None` for one the side file covers with
    /// none. [`Self::sections_at`] has those of a state.
    pub sections: Vec<Option<StripSection>>,
    /// The sections at each state where the control that holds the moment has a
    /// flap table (T3452), whose polars change with its deflection, and with
    /// [`Self::own_speeds`]: empty for a state that did not solve, and without
    /// such a control or speeds.
    pub held_sections: Vec<Vec<Option<StripSection>>>,
    /// The strips (from 0) whose Reynolds or Mach number lies outside a
    /// polar table, whose nearest set stands in.
    pub clamped: Vec<usize>,
    /// Whether the run case has no velocity (T3008): every Reynolds number is
    /// then 0, and every table's lowest set is read.
    pub no_velocity: bool,
    /// Every state and the first stalled one. Its own lift coefficients are
    /// referred to the area of all the strips: use [`Self::cl`] and
    /// [`Self::clmax`].
    pub sweep: StallSweep,
    /// The airplane's lift coefficient at each state, from the decambered
    /// strips on the file's `Sref` ([`airplane_lift`], T2999); `None` for a
    /// state that did not solve.
    pub cl: Vec<Option<f64>>,
    /// The largest of them and its angle (radians); `None` when no state
    /// solved.
    pub clmax: Option<(f64, f64)>,
    /// The peak before it, where the wing stalls and its lift climbs again far
    /// past that ([`first_peak`], T3473).
    pub first_peak: Option<(f64, f64)>,
    /// With [`StallWanted::refine`] the larger of these peaks in fine steps
    /// (T3487).
    pub refined: Option<Refined>,
    /// And the least lift of a wing that stalls upside down ([`Self::clmin`],
    /// T3560), where there is one.
    pub refined_least: Option<Refined>,
    /// With [`StallWanted::induced`] too the best glide in fine steps (T3735),
    /// where there are angles given on both sides of [`Self::best_glide`]'s.
    pub refined_glide: Option<RefinedGlide>,
    /// As [`Self::refined_glide`], but of [`Self::least_sink`] (T3989): the
    /// glide of these fine steps that loses height the most slowly.
    pub refined_sink: Option<RefinedGlide>,
    /// The state that carries each lift of [`StallWanted::at_cl`] (T3749), in
    /// their order.
    pub at_cl: Vec<AtLift>,
    /// And the state that carries level flight at each speed of
    /// [`StallWanted::at_speed`] (T3788).
    pub at_speed: Vec<AtLift>,
    /// The speeds among them whose Reynolds numbers lie outside a polar table
    /// on strips (from 0) that `clamped` hasn't (T3808).
    pub clamped_at_speed: Vec<(f64, Vec<usize>)>,
    /// The lattice's own lift coefficient at each angle, as `cl`: the
    /// solve's `CLff`. With `trimmed` at its deflection, or at the state's
    /// own where it did not solve.
    pub lattice: Vec<f64>,
    /// Every strip's profile drag coefficient at each state (T2736): its
    /// polar's at the angle its section sees, or its `CDCL`'s at its lift
    /// where the side file has no polar for it; `None` for a strip with
    /// neither. Empty for a state that did not solve.
    pub strip_cd: Vec<Vec<Option<f64>>>,
    /// The airplane's profile drag coefficient at each state, from the
    /// strips' on the file's `Sref` ([`airplane_drag`]; a strip with neither
    /// polar nor `CDCL` adds none); `None` for a state that did not solve.
    pub cdvis: Vec<Option<f64>>,
    /// The airplane's pitching moment coefficient at each state about the
    /// state's reference point, from the strips' lift, drag and
    /// section moments ([`pitch_on_sections`], T3060); `None` for a state that
    /// did not solve.
    pub cm: Vec<Option<f64>>,
    /// Where stall starts, `None` when no state is stalled; the message when
    /// no state between two of the sweep's solves.
    pub onset: Result<Option<StallOnset>, String>,
    /// The same for a stall upside down, past a polar's least lift (T3552).
    pub onset_down: Result<Option<StallOnset>, String>,
    /// The roll damping and the controls' rolling moments, when asked for.
    pub roll: Option<RollTable>,
    /// The airplane's induced drag coefficient at each state from its strips'
    /// lift ([`strip_induced_drag`]), when asked for (T3726); `None` for a
    /// state that did not solve.
    pub cdind: Option<Vec<Option<f64>>>,
    /// What the best glide counts besides, as it was given
    /// ([`StallWanted::other_drag`]).
    pub other_drag: Option<f64>,
    /// The run case's `CDo` that the best glide leaves out (T3978): `None`
    /// without the drag, with [`Self::other_drag`], and where it is zero.
    pub left_out_cdo: Option<f64>,
    /// The speed at which the weight needs a lift coefficient of 1
    /// ([`crate::stall_at_speed::unit_lift_speed`]), for the best glide's
    /// (T3981). Left `None` by [`stall_table`], which knows no weight.
    pub unit_lift_speed: Option<f64>,
    /// Whether the table has the columns [`SPEED_POLAR`] (T3985), which need
    /// that speed. Left `false` by [`stall_table`].
    pub speed_polar: bool,
    /// The speeds of the states' polars, when asked for (T4005).
    pub own_speeds: Option<OwnSpeeds>,
    /// Whether another speed reads other polars: the side file has them at
    /// several Reynolds numbers, or at several Mach numbers and the air has one.
    pub goes_with_speed: bool,
    /// Whether that is so for the Mach numbers (T4011).
    pub goes_with_mach: bool,
    /// The steady roll at each state ([`autorotation`]) with the right wing
    /// dropped and with the left, when asked for (T3382); `None` for a state
    /// that did not solve.
    pub spins: Option<Vec<Option<[AutorotationSearch; 2]>>>,
    /// The faster steady rolls past [`Self::spins`]'s, that a harder push
    /// takes the wing to ([`autorotation_beyond`]), when asked for (T3511).
    pub faster_rolls: Option<Vec<Option<[Vec<Autorotation>; 2]>>>,
    /// The yawing moment ([`rolling_yaw`], T3705) in each side's roll of
    /// [`Self::spins`], where it has one, and then in those of
    /// [`Self::faster_rolls`]; with [`Self::spins`].
    pub spin_yaw: Option<Vec<Option<[Vec<SpinYaw>; 2]>>>,
    /// The control that holds [`Self::cm`] at zero, when asked for.
    pub trimmed: Option<Trimmed>,
    /// Where the strips' polars ended before they were carried on
    /// ([`crate::extend_polars::own_ends`]); `None` for polars as they are.
    pub own_ends: Option<Vec<Option<(f64, f64)>>>,
    /// Those at each state's own speed, with [`Self::own_speeds`]; else empty.
    pub own_ends_there: Vec<Vec<Option<(f64, f64)>>>,
    /// The controls without a flap table that turn strips which stall by the
    /// state after the one of [`Self::clmax`] (T3768).
    pub bare_flaps: Vec<String>,
    /// Every strip's name in messages ([`volar_aero::decamber::strip_name`]).
    pub strip_names: Vec<String>,
}

/// The controls, by index, that have no table among `flaps` and turn a strip
/// by [`TURNED`] or more in a state where it stalls (T3768): `stalled` has the
/// strips (from 1) of each of these states.
fn bare_flaps(
    mesh: &Mesh,
    flaps: &[SideFlap],
    stalled: Vec<(Vec<usize>, &OperatingPoint)>,
) -> Vec<usize> {
    let mut bare: Vec<usize> = (0..mesh.n_controls)
        .filter(|k| flaps.iter().all(|f| f.control != *k))
        .collect();
    bare.retain(|k| {
        stalled.iter().any(|(strips, at)| {
            let turn = |n: &usize| strip_deflection(mesh, n - 1, *k, &at.delcon).abs();
            strips.iter().any(|n| turn(n) >= TURNED)
        })
    });
    bare
}

/// The strips' rolling moment, now the library's (T3381).
pub use volar_aero::autorotation::stability_roll;

/// The strips' sections a little below and a little above a control's value,
/// and the degrees between the two ([`flapped_derivative`]).
pub type SectionsAround = (Vec<Option<StripSection>>, Vec<Option<StripSection>>, f64);

/// How far [`sections_around`] goes to each side, degrees: the polars are
/// straight lines there, so it carries round-off alone.
const BESIDE_FLAP: f64 = 1e-6;

/// The sections beside those of the state `point`, `own`, with control
/// `control` (from 0) moved: to one side only at an end of its flap table.
#[must_use]
pub fn sections_around(
    model: (&AvlFile, &Mesh),
    polars: (&SpanPolars, &[SideFlap]),
    reynolds: &[f64],
    point: &OperatingPoint,
    own: &[Option<StripSection>],
    control: usize,
) -> SectionsAround {
    let at = |step: f64| {
        let mut delcon = point.delcon.clone();
        delcon[control] += step;
        let there = polars_of_strips(model, polars, reynolds, (point.mach, &delcon));
        // Outside the table: the state's own.
        there.map_or_else(|_| (own.to_vec(), 0.0), |s| (s.sections, step.abs()))
    };
    let ((below, down), (above, up)) = (at(-BESIDE_FLAP), at(BESIDE_FLAP));
    (below, above, down + up)
}

/// The strips' derivatives with `variable` at the decambered state `at` of
/// `point` (its sections and solution), a control's with the sections `around`
/// it where its deflection changes the strips' polars (T3019); `None` where
/// the strips' equations have no slope.
#[must_use]
pub fn derivative_of(
    (prep, mesh, camber): (&Prepared, &Mesh, &StripCamber),
    point: &OperatingPoint,
    (sections, solution): (&[Option<StripSection>], &Decambered),
    variable: StateVariable,
    around: Option<&SectionsAround>,
) -> Option<StateDerivative> {
    let d = match (around, variable) {
        (Some((below, above, apart)), StateVariable::Control(k)) => {
            let around = (&below[..], &above[..], *apart);
            flapped_derivative(prep, mesh, camber, point, sections, solution, k, around)
        }
        _ => state_derivative(prep, mesh, camber, point, sections, solution, variable),
    };
    d.ok()
}

/// The moments' derivatives at the decambered state `solution` of
/// `point`, with a value for each control (from 0) of `controls`; `None`
/// where the strips' equations have no slope. `around` gives the sections of
/// a control whose deflection changes the strips' polars (T3019).
#[must_use]
#[allow(clippy::too_many_arguments)]
pub fn roll_derivatives(
    prep: &Prepared,
    (file, mesh): (&AvlFile, &Mesh),
    camber: &StripCamber,
    weights: &[StripWeight],
    point: &OperatingPoint,
    sections: &[Option<StripSection>],
    solution: &Decambered,
    controls: &[usize],
    around: &dyn Fn(usize) -> Option<SectionsAround>,
) -> Option<RollDerivatives> {
    let model = (file, mesh);
    let state = YawState {
        model,
        prep,
        camber,
        weights,
        point,
        sections,
        solution,
    };
    let along = |k: usize| {
        let around = around(k);
        let (of, control) = ((prep, mesh, camber), StateVariable::Control(k));
        let d = derivative_of(of, point, (sections, solution), control, around.as_ref())?;
        let roll = stability_roll(model, &d.cl, point.alpha, point.xyz_ref);
        Some((roll, state.control(&d, around.as_ref())))
    };
    let clp = roll_damping(prep, model, camber, point, sections, solution).ok()?;
    let of_controls = controls
        .iter()
        .map(|&k| along(k))
        .collect::<Option<Vec<_>>>()?;
    let (controls, yaw) = of_controls.into_iter().unzip();
    Some(RollDerivatives {
        clp,
        controls,
        cnp: state.roll_rate()?,
        yaw,
        yaw_rate: state.yaw_rate()?,
    })
}

/// One side's search for `point.autorotation` in the JSON.
/// `yaw` has the yawing moment in its steady roll and then in the faster ones,
/// with their slopes (T3724).
fn spin_json(
    s: &AutorotationSearch,
    faster: Option<&Vec<Autorotation>>,
    yaw: &[SpinYaw],
    why: impl Fn(&DecamberError) -> String,
) -> Value {
    let found = s.found.as_ref();
    let faster = faster.map(|all| {
        let one = |(a, yaw): (&Autorotation, &SpinYaw)| {
            json!({
                "rate": number(a.rate),
                "from": number(a.from),
                "moment": number(a.moment),
                "Clp": a.damping.map(number),
                "Cn": number(yaw.cn),
                "Cnr": yaw.cnr.map(number),
            })
        };
        let all = all.iter().zip(yaw.iter().skip(1));
        all.map(one).collect::<Vec<_>>()
    });
    json!({
        "faster": faster.unwrap_or_default(),
        "rate": found.map(|a| number(a.rate)),
        "from": s.driven_from.map(number),
        "moment": found.map(|a| number(a.moment)),
        "Clp": found.and_then(|a| a.damping).map(number),
        "Cn": found.and(yaw.first()).map(|yaw| number(yaw.cn)),
        "Cnr": found.and(yaw.first()).and_then(|yaw| yaw.cnr).map(number),
        "to": number(s.to),
        "message": s.stopped.as_ref().map(why),
    })
}

/// Whether a table of `polars` has sets at several Reynolds numbers, so that a
/// strip's polar goes with its own.
fn reads_reynolds(polars: &SpanPolars) -> bool {
    let several = |table: &Vec<volar_io::polar::PolarSet>| {
        table.iter().any(|s| s.reynolds != table[0].reynolds)
    };
    polars.tables.iter().any(several)
}

/// Whether a table of `polars` has sets at several Mach numbers, so that a
/// strip's polar in air at `mach` goes with its speed (T4011). With the
/// Karman-Tsien rule they are all of Mach 0.
fn reads_mach(polars: &SpanPolars, mach: f64) -> bool {
    let several =
        |table: &Vec<volar_io::polar::PolarSet>| table.iter().any(|s| s.mach != table[0].mach);
    mach > 0.0 && !polars.karman_tsien && polars.tables.iter().any(several)
}

/// The Mach number that `polars` are read at for a state that flies at `over`
/// times the speed of Mach `mach` (T4011): `over` times it where they are given
/// at several. A strip's section then has the lattice's slope at its polar's
/// own Mach number, as any other, so that the lift short of stall stays the
/// lattice's.
fn polar_mach(polars: &SpanPolars, mach: f64, over: f64) -> f64 {
    match reads_mach(polars, mach) {
        true => mach * over,
        false => mach,
    }
}

/// A CSV cell, in quotes when it needs them.
pub(crate) fn csv_cell(text: &str) -> String {
    if text.contains(['"', ',', '\n']) {
        format!("\"{}\"", text.replace('"', "\"\""))
    } else {
        text.to_string()
    }
}

/// Why the roll damping (`damping`) or the steady rolls (`autorotation`) have no
/// answer for `file`: it is half an airplane with its image (`iYsym`). `None`
/// for a whole one, or with neither.
#[must_use]
pub fn half_refusal(file: &AvlFile, damping: bool, autorotation: bool) -> Option<String> {
    let what = match (damping, autorotation) {
        (true, _) => "the roll damping",
        (false, true) => "autorotation",
        (false, false) => return None,
    };
    let half = file.header.iysym;
    (half != 0).then(|| {
        format!(
            "{what} needs both halves of the airplane, and the file has one and its image \
             (iYsym {half})"
        )
    })
}

/// The sweep of `alphas` (radians, in the order given: up and back down
/// follows the stalled branch down) about the state `point`, the strips'
/// polars read at the Reynolds numbers `reynolds` and those of the flap
/// tables at the state's deflections. States that Newton's steps
/// from the last one don't reach come from
/// [`DecamberOptions::follow`]. The design variables are zero, or those
/// `prep` has built in ([`Prepared::twisted`]). `wanted` adds the rolling
/// moment's derivatives (T3010) and the steady roll rates (T3382) at every
/// state, and may have a control hold the pitching moment at zero (T3448).
///
/// # Errors
/// The message of polars that give a strip no lift curve, of a deflection
/// outside its flap table, or of a roll in `wanted` for half an airplane
/// (`iYsym`).
pub fn stall_table(
    prep: &Prepared,
    (file, mesh): (&AvlFile, &Mesh),
    polars: (&SpanPolars, &[SideFlap]),
    reynolds: &[f64],
    point: &OperatingPoint,
    alphas: &[f64],
    wanted: StallWanted,
) -> Result<StallTable, String> {
    let at = (reynolds, point.mach);
    table_of_air(prep, (file, mesh), polars, at, point, alphas, wanted)
}

/// [`stall_table`] with the polars at the Mach number `air` of another
/// speed than the one of `point`, which the lattice has (T4017).
fn table_of_air(
    prep: &Prepared,
    (file, mesh): (&AvlFile, &Mesh),
    polars: (&SpanPolars, &[SideFlap]),
    (reynolds, air): (&[f64], f64),
    point: &OperatingPoint,
    alphas: &[f64],
    wanted: StallWanted,
) -> Result<StallTable, String> {
    if let Some(why) = half_refusal(file, wanted.damping, wanted.autorotation) {
        return Err(why);
    }
    let at = (air, &point.delcon[..]);
    let (sections, camber) = strips(prep, (file, mesh), polars, reynolds, at)?;
    let StripSections {
        sections,
        mut clamped,
    } = sections;
    let opts = DecamberOptions {
        follow: true,
        ..DecamberOptions::default()
    };
    let weights = strip_weights(file).map_err(|e| format!("spanwise spacing: {e}"))?;
    // T3184: a polar is of its section as drawn, so a deflected control adds
    // the lattice's own moment, but for one whose flap table the strips read;
    // a strip without a polar keeps its camber's too.
    // The pitching moment of a state's strips with their profile drag `cd`.
    type Sections = [Option<StripSection>];
    let pitch = |at: &OperatingPoint, d: &Decambered, cd: &[Option<f64>], sections: &Sections| {
        let induced = strip_induced_drag((file, mesh), &d.cl, at.mach);
        let own = lattice_moments(mesh, sections, polars.1, (at.mach, &at.delcon));
        pitch_on_sections((file, mesh), (sections, d), (cd, &induced), &own, at)
    };
    let tolerance = ONSET_TOLERANCE.to_radians();
    let flaps = match wanted.cm_zero {
        Some(control) => flap_table(polars, control, point.mach)?,
        None => None,
    };
    let moment = |at: &OperatingPoint, d: &Decambered, sections: &Sections| {
        pitch(at, d, &strip_drag(sections, &weights, d), sections)
    };
    let held = wanted.cm_zero.map(|control| HeldMoment {
        control,
        moment: &moment,
        table: flaps.as_ref(),
    });
    // T4005: each state's speed over the run case's, and the sections there.
    // Polars that no speed changes need no search for it.
    let goes_with_speed = reads_reynolds(polars.0) || reads_mach(polars.0, point.mach);
    let unit_over = match (wanted.own_speed, wanted.unit_lift_speed) {
        (None, _) => None,
        (Some(velocity), Some(unit)) if velocity > 0.0 => Some(unit / velocity),
        _ => return Err("the states' own speeds need a velocity and a weight".to_string()),
    };
    // The airplane's drag coefficient with the strips' profile drag `cd`.
    let drag_with = |d: &Decambered, cd: &[Option<f64>]| {
        let cdind = strip_induced_drag((file, mesh), &d.cl, point.mach);
        let cdind: Vec<Option<f64>> = cdind.into_iter().map(Some).collect();
        let of = |cd: &[Option<f64>]| airplane_drag((file, mesh), cd);
        of(cd) + of(&cdind) + wanted.other_drag.unwrap_or(0.0)
    };
    let over_of = |d: &Decambered, sections: &Sections| {
        let cl = Some(airplane_lift((file, mesh), &d.cl)).filter(|cl| *cl > LIFTS)?;
        let drag = drag_with(d, &strip_drag(sections, &weights, d));
        (drag > 0.0).then(|| glide_speed(unit_over.unwrap_or(1.0), cl, cl / drag).0)
    };
    let strips_at = |over: f64| {
        let re: Vec<f64> = reynolds.iter().map(|re| re * over).collect();
        let mach = polar_mach(polars.0, point.mach, over);
        polars_of_strips((file, mesh), polars, &re, (mach, at.1))
    };
    // Why there were none, which a solver's error can't hold.
    let no_sections = std::cell::RefCell::new(None);
    let sections_over = |over: f64| match strips_at(over) {
        Ok(there) => Ok(there.sections),
        Err(why) => {
            no_sections.replace(Some(why));
            Err(DecamberError::NoSections)
        }
    };
    let speed = |_: &OperatingPoint, d: &Decambered, sections: &Sections| over_of(d, sections);
    let own = OwnSpeed {
        sections: &sections_over,
        speed: &speed,
    };
    let own = unit_over.map(|_| &own).filter(|_| goes_with_speed);
    let sweep_flown = |alphas: &[f64]| {
        let flown = |own| {
            stall_sweep_flown(
                prep,
                mesh,
                &camber,
                point,
                alphas,
                opts,
                held.as_ref(),
                own,
                tolerance,
            )
        };
        own.map(flown)
    };
    let (flown, mut overs) = sweep_flown(alphas).unzip();
    if let Some(why) = no_sections.take() {
        return Err(why);
    }
    let mut held_sections = Vec::new();
    let (sweep, onset, onset_down, trimmed) = if let Some(held) = &held {
        let (control, names) = (held.control, file.control_names());
        let found = flown.unwrap_or_else(|| {
            stall_sweep_held(
                prep, mesh, &camber, point, alphas, &sections, opts, held, tolerance,
            )
        });
        let trimmed = Trimmed {
            control: names[control].to_string(),
            deflections: found.deflections,
            stops: wanted.stops,
            refined: None,
            other: None,
        };
        let own = found.sections;
        let trimmed = Some((control, trimmed, own));
        (found.sweep, found.onset, found.onset_down, trimmed)
    } else if let Some(found) = flown {
        held_sections = found.sections;
        (found.sweep, found.onset, found.onset_down, None)
    } else {
        let sweep = stall_sweep(prep, mesh, &camber, point, alphas, &sections, opts);
        let onset = stall_onset(
            prep, mesh, &camber, point, &sections, opts, &sweep, tolerance,
        );
        let down = stall_onset_down(
            prep, mesh, &camber, point, &sections, opts, &sweep, tolerance,
        );
        (sweep, onset, down, None)
    };
    let onset = onset.map_err(|e| e.on_mesh(mesh));
    let onset_down = onset_down.map_err(|e| e.on_mesh(mesh));
    // Each state with its own angle and trimmed deflection.
    let states: Vec<OperatingPoint> = (alphas.iter().enumerate())
        .map(|(k, &alpha)| {
            let mut at = OperatingPoint {
                alpha,
                ..point.clone()
            };
            if let Some((control, trimmed, _)) = &trimmed
                && let Some(deflection) = trimmed.deflections[k]
            {
                at.delcon[*control] = deflection;
            }
            at
        })
        .collect();
    let trimmed = trimmed.map(|(_, trimmed, own)| {
        held_sections = own;
        trimmed
    });
    let held_sections = held_sections;
    let sections_at = |k| sections_of(&sections, &held_sections, k);
    if unit_over.is_some() {
        let solved = sweep.points.iter().enumerate();
        let all = || solved.map(|(k, p)| over_of(p.solution.as_ref().ok()?, sections_at(k)));
        let overs = overs.get_or_insert_with(|| all().collect());
        // The strips that any state reads past a table's edge; the run case's
        // count where a state has its speed.
        let solved = sweep.points.iter().map(|p| p.solution.is_ok());
        if !solved
            .zip(overs.iter())
            .any(|(solved, over)| solved && over.is_none())
        {
            clamped.clear();
        }
        for over in overs.iter().flatten() {
            clamped.extend(strips_at(*over)?.clamped);
        }
        clamped.sort_unstable();
        clamped.dedup();
    }
    // The Reynolds numbers and the Mach number that state `k`'s polars are read at.
    let read_at = |k: usize| -> (Vec<f64>, f64) {
        let Some(over) = overs.as_ref().and_then(|o| o[k]) else {
            return (reynolds.to_vec(), air);
        };
        let re = reynolds.iter().map(|re| re * over).collect();
        (re, polar_mach(polars.0, point.mach, over))
    };
    let designs = vec![0.0; mesh.n_designs];
    let lattice = states
        .iter()
        .map(|p| airplane_lift((file, mesh), &prep.strip_cl0(mesh, p, &designs)))
        .collect();
    let strip_cd: Vec<Vec<Option<f64>>> = sweep
        .points
        .iter()
        .enumerate()
        .map(|(k, p)| {
            let Ok(d) = &p.solution else {
                return Vec::new();
            };
            strip_drag(sections_at(k), &weights, d)
        })
        .collect();
    let cdvis = strip_cd
        .iter()
        .map(|cd| (!cd.is_empty()).then(|| airplane_drag((file, mesh), cd)))
        .collect();
    let cm = (sweep.points.iter().zip(&states))
        .zip(&strip_cd)
        .enumerate()
        .map(|(k, ((p, at), cd))| Some(pitch(at, p.solution.as_ref().ok()?, cd, sections_at(k))))
        .collect();
    let cl: Vec<Option<f64>> = sweep
        .points
        .iter()
        .map(|p| {
            let d = p.solution.as_ref().ok()?;
            Some(airplane_lift((file, mesh), &d.cl))
        })
        .collect();
    let mut clmax: Option<(f64, f64)> = None;
    for (p, cl) in sweep.points.iter().zip(&cl) {
        if let Some(cl) = *cl
            && clmax.is_none_or(|(most, _)| cl > most)
        {
            clmax = Some((cl, p.alpha));
        }
    }
    let lift: Vec<_> = (sweep.points.iter().zip(&cl))
        .map(|(p, cl)| (p.alpha, *cl))
        .collect();
    let roll = wanted.damping.then(|| {
        let names = file.control_names();
        let controls: Vec<usize> = (0..mesh.n_controls).collect();
        let around = |(state, k): (usize, usize), at: &OperatingPoint, own: &Sections| {
            let flapped = polars.1.iter().any(|f| f.control == k);
            let model = (file, mesh);
            flapped.then(|| {
                let (re, mach) = read_at(state);
                let at = OperatingPoint { mach, ..at.clone() };
                sections_around(model, polars, &re, &at, own, k)
            })
        };
        let states = sweep.points.iter().zip(&states).enumerate();
        let states = states.map(|(k, (p, at))| {
            let solution = p.solution.as_ref().ok()?;
            let model = (file, mesh);
            let own = sections_at(k);
            let around = |control| around((k, control), at, own);
            let (camber, weights) = (&camber, &weights[..]);
            roll_derivatives(
                prep, model, camber, weights, at, own, solution, &controls, &around,
            )
        });
        RollTable {
            states: states.collect(),
            names: names.iter().map(ToString::to_string).collect(),
            controls,
        }
    });
    let cdind = wanted.induced.then(|| {
        let states = sweep.points.par_iter().zip(&states);
        let of = states.map(|(p, at)| {
            let cl = &p.solution.as_ref().ok()?.cl;
            let cd = strip_induced_drag((file, mesh), cl, at.mach);
            let cd: Vec<Option<f64>> = cd.into_iter().map(Some).collect();
            Some(airplane_drag((file, mesh), &cd))
        });
        of.collect()
    });
    // Each search starts from its own state, so they run side by side.
    let spins = wanted.autorotation.then(|| {
        let states = sweep.points.par_iter().zip(&states).enumerate();
        let states = states.map(|(k, (p, at))| {
            let solution = p.solution.as_ref().ok()?;
            let model = (file, mesh);
            let own = sections_at(k);
            let to = |right| autorotation(prep, model, &camber, at, own, solution, opts, right);
            Some(rayon::join(|| to(true), || to(false)).into())
        });
        states.collect()
    });
    let faster_rolls = spins.as_ref().filter(|_| wanted.faster_rolls);
    let faster_rolls = faster_rolls.map(|spins: &Vec<Option<[AutorotationSearch; 2]>>| {
        let states = spins.par_iter().zip(&states).enumerate();
        let states = states.map(|(k, (sides, at))| {
            let own = sections_at(k);
            let past = |right: bool| {
                let model = (file, mesh);
                let next = |a: &Autorotation| {
                    autorotation_beyond(prep, model, &camber, at, own, a, opts, right).found
                };
                let first = sides.as_ref()?[usize::from(!right)].found.as_ref();
                let all = std::iter::successors(first.and_then(next), next);
                Some(all.collect::<Vec<_>>())
            };
            let (right, left) = rayon::join(|| past(true), || past(false));
            Some([right?, left?])
        });
        states.collect()
    });
    let spin_yaw = spins.as_ref().map(|spins| {
        let of_state = |(k, sides): (usize, &Option<[AutorotationSearch; 2]>)| {
            let sides = sides.as_ref()?;
            let past = faster_rolls.as_ref().and_then(|f: &Vec<_>| f[k].as_ref());
            Some([0, 1].map(|side| {
                let past = past.iter().flat_map(|past| &past[side]);
                let all = sides[side].found.iter().chain(past);
                all.map(|a| {
                    rolling_yaw(
                        ((file, mesh), prep, &camber),
                        &weights,
                        &states[k],
                        sections_at(k),
                        a,
                    )
                })
                .collect()
            }))
        };
        spins.iter().enumerate().map(of_state).collect()
    });
    let mut table = StallTable {
        sections,
        held_sections,
        clamped,
        no_velocity: !reynolds.is_empty() && reynolds.iter().all(|re| *re == 0.0),
        sweep,
        cl,
        clmax,
        first_peak: first_peak(&lift),
        refined: None,
        refined_least: None,
        refined_glide: None,
        refined_sink: None,
        other_drag: wanted.other_drag,
        left_out_cdo: (wanted.induced && wanted.other_drag.is_none() && point.cdref != 0.0)
            .then_some(point.cdref),
        unit_lift_speed: wanted.unit_lift_speed.filter(|_| wanted.induced),
        speed_polar: false,
        goes_with_speed,
        goes_with_mach: reads_mach(polars.0, point.mach),
        own_speeds: (wanted.own_speed.zip(overs.clone()))
            .map(|(velocity, over)| OwnSpeeds { velocity, over }),
        at_cl: Vec::new(),
        at_speed: Vec::new(),
        clamped_at_speed: Vec::new(),
        lattice,
        strip_cd,
        cdvis,
        cm,
        onset,
        onset_down,
        roll,
        cdind,
        spins,
        faster_rolls,
        spin_yaw,
        trimmed,
        own_ends: None,
        own_ends_there: Vec::new(),
        bare_flaps: Vec::new(),
        strip_names: (0..mesh.strips.len())
            .map(|i| volar_aero::decamber::strip_name(mesh, i))
            .collect(),
    };
    // T3768: by the state after the largest lift, where a flapped strip's stall
    // may have ended the climb, and at the onset itself.
    let bare = {
        let most = table.clmax.map(|(cl, _)| Some(cl));
        let most = table.cl.iter().position(|cl| Some(*cl) == most);
        let to = most.map_or(0, |k| k + 2);
        let of = |(k, at): (usize, _)| Some((table.stalled(k)?, at));
        let by_then = states.iter().enumerate().take(to).filter_map(of);
        let onset = table.onset.as_ref().ok().and_then(Option::as_ref);
        let onset = onset.and_then(|o| {
            let far = |p: &&OperatingPoint| (p.alpha - o.alpha).abs();
            let nearest = states.iter().min_by(|a, b| far(a).total_cmp(&far(b)))?;
            Some((vec![o.strip + 1], nearest))
        });
        bare_flaps(mesh, polars.1, by_then.chain(onset).collect())
    };
    let names = file.control_names();
    table.bare_flaps = bare.into_iter().map(|k| names[k].to_string()).collect();
    if let Some(held) = held.as_ref().filter(|_| wanted.also_held)
        && let Some((state, cl)) = table.most_held()
        && let Ok(from) = &table.sweep.points[state].solution
    {
        // At the speed of the state.
        let there = own.map(|_| {
            let (re, mach) = read_at(state);
            polars_of_strips((file, mesh), polars, &re, (mach, at.1))
        });
        let there = there.transpose()?;
        let of = there.as_ref().map_or(&table.sections, |s| &s.sections);
        let at = &states[state];
        let others = other_deflections(prep, mesh, &camber, at, of, from, opts, held, wanted.stops);
        let others = others.iter().map(|(deflection, d)| OtherHeld {
            state,
            deflection: *deflection,
            cl: airplane_lift((file, mesh), &d.cl),
        });
        let most = others.max_by(|a, b| a.cl.total_cmp(&b.cl));
        if let Some(trimmed) = &mut table.trimmed {
            trimmed.other = most.filter(|o| o.cl > cl + MORE_LIFT * cl.abs());
        }
    }
    // The states at the `fine` angles, the deflection of the control that
    // holds the moment at each, and the sections that this gives them.
    let swept = |fine: &[f64]| {
        let of = &table.sections[..];
        if let Some((found, _)) = sweep_flown(fine) {
            let mut trims = found.deflections;
            trims.resize(fine.len(), None);
            return (found.sweep, trims, found.sections);
        }
        match &held {
            Some(held) => {
                let found =
                    stall_sweep_held(prep, mesh, &camber, point, fine, of, opts, held, tolerance);
                (found.sweep, found.deflections, found.sections)
            }
            None => {
                let sweep = stall_sweep(prep, mesh, &camber, point, fine, of, opts);
                (sweep, vec![None; fine.len()], Vec::new())
            }
        }
    };
    let at_lift = |wanted_cl: f64, speed: Option<f64>| {
        let of = (alphas.iter().copied()).zip(table.cl.iter().copied());
        let bracket = between(&of.collect::<Vec<_>>(), wanted_cl);
        let found = bracket.and_then(|bracket| {
            let from = bracket[0].0;
            // A strip past stall depends on the way there: from the first angle.
            let lift = |alpha: f64| {
                let angles = [from, alpha];
                let angles = &angles[usize::from(alpha == from)..];
                let (sweep, trims, own) = swept(angles);
                let k = angles.len() - 1;
                let d = sweep.points[k].solution.as_ref().ok()?;
                let sections = sections_of(&table.sections, &own, k);
                let mut at = OperatingPoint {
                    alpha,
                    ..point.clone()
                };
                if let (Some(held), Some(deg)) = (wanted.cm_zero, trims[k]) {
                    at.delcon[held] = deg;
                }
                let cd = strip_drag(sections, &weights, d);
                let induced = wanted.induced.then(|| {
                    let cd = strip_induced_drag((file, mesh), &d.cl, at.mach);
                    let cd: Vec<Option<f64>> = cd.into_iter().map(Some).collect();
                    airplane_drag((file, mesh), &cd)
                });
                let down = stall_margins_down(sections, d);
                let margins = stall_margins(sections, d).into_iter().zip(down);
                let carried = CarriedAt {
                    alpha,
                    trim: trims[k],
                    cdvis: airplane_drag((file, mesh), &cd),
                    cdind: induced,
                    cm: pitch(&at, d, &cd, sections),
                    stalled: margins
                        .filter(|(up, down)| [up, down].into_iter().flatten().any(|m| *m < 0.0))
                        .count(),
                };
                Some((airplane_lift((file, mesh), &d.cl), carried))
            };
            Ok(search(bracket, wanted_cl, lift)?.1)
        });
        AtLift {
            cl: wanted_cl,
            speed,
            found,
        }
    };
    let at_cl = wanted.at_cl.iter().map(|&cl| at_lift(cl, None));
    let at_cl = at_cl.collect();
    let at_speed = wanted.at_speed.iter();
    let at_speed = at_speed.map(|at| {
        let re: Vec<f64> = reynolds.iter().map(|re| re * at.over).collect();
        let mach = polar_mach(polars.0, point.mach, at.over);
        let there = polars_of_strips((file, mesh), polars, &re, (mach, &point.delcon))?;
        let more = there.clamped.into_iter();
        let more: Vec<usize> = more.filter(|j| !table.clamped.contains(j)).collect();
        // T3808: the curve of the wing at that speed, where it is another one.
        let same = at.over == 1.0 && own.is_none();
        let own = if same || !goes_with_speed {
            at_lift(at.cl, Some(at.speed))
        } else {
            let wanted = StallWanted {
                induced: wanted.induced,
                cm_zero: wanted.cm_zero,
                at_cl: &[at.cl],
                ..StallWanted::default()
            };
            let air = (&re[..], mach);
            let there = table_of_air(prep, (file, mesh), polars, air, point, alphas, wanted)?;
            let found = there.at_cl.into_iter().next();
            AtLift {
                speed: Some(at.speed),
                ..found.expect("one lift has one answer")
            }
        };
        Ok::<_, String>((own, (at.speed, more)))
    });
    let at_speed: (Vec<_>, Vec<_>) = (at_speed.collect::<Result<Vec<_>, _>>()?)
        .into_iter()
        .unzip();
    (table.at_cl, table.at_speed) = (at_cl, at_speed.0);
    table.clamped_at_speed = at_speed.1;
    table.clamped_at_speed.retain(|(_, more)| !more.is_empty());
    if !wanted.refine {
        return Ok(table);
    }
    // Whether `from`, the first of some fine angles, has a strip stalled.
    let stalled_from = |from: f64, down: bool| {
        !(0..alphas.len()).any(|k| alphas[k] == from && table.none_stalled(k, down) == Some(true))
    };
    // The lift and the deflection at each of the `fine` angles.
    let solved = |fine: &[f64]| -> Vec<FineState> {
        let (sweep, trims, _) = swept(fine);
        let states = sweep.points.iter().zip(trims);
        let states = states.map(|(p, trim)| {
            let cl = p.solution.as_ref().ok();
            (cl.map(|d| airplane_lift((file, mesh), &d.cl)), trim)
        });
        states.collect()
    };
    let refined = |fine: &[f64], states: &[FineState], of: &'static str| {
        let least = of == "CLmin";
        let k = match least {
            true => {
                let up = states.iter().map(|(cl, trim)| (cl.map(|cl| -cl), *trim));
                largest(&up.collect::<Vec<_>>(), |_| true)?
            }
            false => largest(states, |_| true)?,
        };
        Some(Refined {
            cl: (states[k].0?, fine[k]),
            of,
            trim: states[k].1,
            range: (fine[0], fine[fine.len() - 1]),
            stalled: stalled_from(fine[0], least),
        })
    };
    let fine = table.fine_angles();
    let states = fine.as_deref().map(&solved);
    let whole = (fine.as_ref().zip(states.as_ref())).and_then(|(fine, states)| {
        let first = table.first_peak.is_some();
        refined(fine, states, if first { "first_peak" } else { "CLmax" })
    });
    let least = table.fine_angles_down();
    let least = least.and_then(|fine| refined(&fine, &solved(&fine), "CLmin"));
    // Between the stops, over angles that are often the same.
    let within = wanted.stops.zip(table.fine_angles_within_stops());
    let within = within.and_then(|((least, most), angles)| {
        let between = |deg: f64| (least..=most).contains(&deg);
        let mut states = match states {
            Some(states) if fine.as_ref() == Some(&angles) => states,
            _ => solved(&angles),
        };
        let past = |state: &FineState| state.1.is_some_and(|deg| !between(deg));
        let k = largest(&states, |s| s.1.is_some_and(between))?;
        let before = k > 0 && past(&states[k - 1]);
        let after = k + 1 < states.len() && past(&states[k + 1]);
        let mut finer = angles.clone();
        if before || after {
            finer.truncate(k);
            if before {
                finer.extend(between_angles(angles[k - 1], angles[k], STOPS_PER_DEGREE));
            }
            finer.push(angles[k]);
            if after {
                finer.extend(between_angles(angles[k], angles[k + 1], STOPS_PER_DEGREE));
                finer.push(angles[k + 1]);
            }
            states = solved(&finer);
        }
        // A state past a stop has no lift that counts.
        for (cl, trim) in &mut states {
            *cl = cl.filter(|_| trim.is_some_and(between));
        }
        let mut found = refined(&finer, &states, "CLmax")?;
        found.range.1 = angles[angles.len() - 1];
        Some(found)
    });
    // T3735: the best glide, with the drag of each state's own sections.
    let glides = |fine: &[f64]| -> Vec<Option<RefinedGlide>> {
        let (sweep, trims, own) = swept(fine);
        let glide = |k: usize| {
            let d = sweep.points[k].solution.as_ref().ok()?;
            let cdvis = strip_drag(sections_of(&table.sections, &own, k), &weights, d);
            let drag = drag_with(d, &cdvis);
            let cl = airplane_lift((file, mesh), &d.cl);
            (drag > 0.0).then(|| (cl / drag, cl))
        };
        let (range, stalled) = (
            (fine[0], fine[fine.len() - 1]),
            stalled_from(fine[0], false),
        );
        let states = (0..fine.len()).map(|k| {
            glide(k).map(|(glide, cl)| RefinedGlide {
                best: (glide, fine[k]),
                cl,
                trim: trims[k],
                range,
                stalled,
            })
        });
        states.collect()
    };
    // The one of the fine angles with the largest `of`. Angles given downwards
    // can leave strips stalled where these, solved upwards, have none (T3989):
    // while the last of them is the best it goes on up from there.
    let finest = |angles: Option<Vec<f64>>, of: &dyn Fn(&RefinedGlide) -> Option<f64>| {
        let mut angles = angles?;
        loop {
            let states = glides(&angles).into_iter().flatten();
            let rated = states.filter_map(|g| Some((of(&g)?, g)));
            let (_, best) = rated.reduce(|a, b| if b.0 > a.0 { b } else { a })?;
            let last = best.range.1;
            let on = table
                .fine_about(last, None)
                .filter(|on| best.best.1 == last && on[on.len() - 1] > last);
            match on {
                Some(on) => angles = on,
                None => return Some(best),
            }
        }
    };
    let glide = finest(table.fine_angles_glide(), &|g| Some(g.best.0));
    // T3989: the least sink rate.
    let slowest = finest(table.fine_angles_sink(), &|g| {
        let (_, sink) = table.glide_speed(Some(g.cl).filter(|cl| *cl > LIFTS)?, g.best.0)?;
        Some(-sink)
    });
    (table.refined, table.refined_least) = (whole, least);
    (table.refined_glide, table.refined_sink) = (glide, slowest);
    if let Some(trimmed) = &mut table.trimmed {
        trimmed.refined = within;
    }
    Ok(table)
}

/// The lift coefficient of a state of a fine sweep, `None` where it did not
/// solve, and the deflection (degrees) of the control that holds the moment.
type FineState = (Option<f64>, Option<f64>);

/// The first of `states` with the largest lift among those that `counts`.
fn largest(states: &[FineState], counts: impl Fn(&FineState) -> bool) -> Option<usize> {
    let mut top: Option<(usize, f64)> = None;
    for (k, state) in states.iter().enumerate() {
        if let Some(cl) = state.0.filter(|_| counts(state))
            && top.is_none_or(|(_, most)| cl > most)
        {
            top = Some((k, cl));
        }
    }
    top.map(|(k, _)| k)
}

/// The angles (radians) between `from` and `to` that are whole multiples of a
/// `per_degree`th of a degree, without the ends.
fn between_angles(from: f64, to: f64, per_degree: f64) -> Vec<f64> {
    let step = |a: f64| a.to_degrees() * per_degree;
    let between = (step(from) + 1e-9).floor() as i64 + 1..(step(to) - 1e-9).ceil() as i64;
    let between = between.map(|i| (i as f64 / per_degree).to_radians());
    between.collect()
}

/// How far past the stall (radians, 5 deg) the lift has to pass its peak again
/// for that to be another climb: just past it one strip after the other stalls,
/// and the lift jumps up and down.
const CLIMBS_AGAIN: f64 = 5.0 * std::f64::consts::PI / 180.0;

/// The least `CL` that counts as lift for the best glide: sums that cancel
/// leave about 1e-17 where another math library rounds a sine differently.
const LIFTS: f64 = 1e-9;

/// The peak of the lift at the stall itself (T3473), its `CL` and angle, where
/// the lift climbs past it again 5 degrees or more further on: the
/// largest of `states` (angle, radians, and `CL`) on the first way up before a
/// fall of [`STALL_DROP`], as a section's stall is told from a wiggle. `None`
/// where the lift falls no such way or never gets as high again, so that the
/// largest lift is the stall's, and where it falls from the first state on,
/// which tells no peak (T3474).
#[must_use]
pub fn first_peak(states: &[(f64, Option<f64>)]) -> Option<(f64, f64)> {
    let up = (1..states.len()).find(|&k| states[k].0 <= states[k - 1].0);
    let up = &states[..up.unwrap_or(states.len())];
    let mut solved = up.iter().filter_map(|&(alpha, cl)| Some((cl?, alpha)));
    let first = solved.next()?;
    let (mut top, mut fallen) = (first, false);
    for (cl, alpha) in solved {
        if cl <= top.0 {
            fallen |= top.0 > 0.0 && cl < top.0 * (1.0 - STALL_DROP);
        } else if fallen && alpha - top.1 >= CLIMBS_AGAIN * (1.0 - 1e-9) {
            return (top.1 > first.1).then_some(top);
        } else {
            (top, fallen) = ((cl, alpha), false);
        }
    }
    None
}

/// What helps where a state needs a polar past its end, for the summary's last
/// line (T3550).
pub const PAST_THE_END: &str = "for angles past a polar's end see \
    https://github.com/KAISHI0424/VOLAR/blob/main/docs/stall.md#past-the-end-of-the-polars";

/// Whether a dropped wing settles at a steady roll, to one side or the other.
fn settles(rolls: &Option<[AutorotationSearch; 2]>) -> bool {
    let sides = rolls.iter().flatten();
    sides.into_iter().any(|side| side.found.is_some())
}

/// The sections of the strips at state `k` ([`StallTable::sections_at`]).
fn sections_of<'a>(
    sections: &'a [Option<StripSection>],
    held: &'a [Vec<Option<StripSection>>],
    k: usize,
) -> &'a [Option<StripSection>] {
    held.get(k)
        .filter(|s| !s.is_empty())
        .map_or(sections, |s| s)
}

impl StallTable {
    /// Each strip's section polar at state `k`: that of a strip which the
    /// control that holds the moment moves is its flap table's at the state's
    /// deflection (T3452).
    #[must_use]
    pub fn sections_at(&self, k: usize) -> &[Option<StripSection>] {
        sections_of(&self.sections, &self.held_sections, k)
    }

    /// The yawing moment in the steady roll at state `k` with the right wing
    /// dropped (`side` 0) or the left (1), `None` without such a roll.
    #[must_use]
    pub fn spin_yaw(&self, k: usize, side: usize) -> Option<f64> {
        let sides = self.spin_yaw.as_ref()?[k].as_ref()?;
        sides[side].first().map(|yaw| yaw.cn)
    }

    /// The strips (from 1) past their polar's largest lift at state `k`;
    /// `None` for a state that did not solve.
    #[must_use]
    pub fn stalled(&self, k: usize) -> Option<Vec<usize>> {
        let solution = self.sweep.points[k].solution.as_ref().ok()?;
        let margins = stall_margins(self.sections_at(k), solution);
        let past = |i: &usize| margins[*i].is_some_and(|m| m < 0.0);
        Some((0..margins.len()).filter(past).map(|i| i + 1).collect())
    }

    /// The strips (from 1) past their polar's least lift at state `k`, stalled
    /// upside down (T3552); `None` for a state that did not solve.
    #[must_use]
    pub fn stalled_down(&self, k: usize) -> Option<Vec<usize>> {
        let solution = self.sweep.points[k].solution.as_ref().ok()?;
        let margins = stall_margins_down(self.sections_at(k), solution);
        let past = |i: &usize| margins[*i].is_some_and(|m| m < 0.0);
        Some((0..margins.len()).filter(past).map(|i| i + 1).collect())
    }

    /// Where a stall upside down starts, `None` without one: with the message
    /// when no state between two of the sweep's solves, and then the first
    /// stalled state's angle and strip.
    #[must_use]
    pub fn starts_down(&self) -> Option<(StallOnset, Option<&str>)> {
        let message = match &self.onset_down {
            Ok(onset) => return onset.map(|o| (o, None)),
            Err(message) => message,
        };
        let points = self.sweep.points.iter().enumerate();
        let mut worsts = points.filter_map(|(k, p)| {
            let margins = stall_margins_down(self.sections_at(k), p.solution.as_ref().ok()?);
            let past = margins.iter().enumerate();
            let past = past.filter_map(|(i, m)| m.filter(|m| *m < 0.0).map(|m| (i, m)));
            let (strip, _) = past.reduce(|a, b| if b.1 < a.1 - 1e-7 { b } else { a })?;
            let (alpha, below) = (p.alpha, None);
            Some(StallOnset {
                alpha,
                below,
                strip,
            })
        });
        worsts.next().map(|first| (first, Some(&**message)))
    }

    /// The strips (from 1) whose section sees an angle outside
    /// [`Self::own_ends`] (T3469): their lift and drag at state `k` are made
    /// up. `None` for a state that did not solve, or without carried-on polars.
    #[must_use]
    pub fn made_up(&self, k: usize) -> Option<Vec<usize>> {
        let own = self.own_ends_there.get(k).or(self.own_ends.as_ref())?;
        let d = self.sweep.points[k].solution.as_ref().ok()?;
        Some(crate::extend_polars::made_up(self.sections_at(k), own, d))
    }

    /// Says that the strips' polars were carried on ([`crate::extend_polars`])
    /// from `polars`, as `reynolds` and the Mach number and deflections `at` read them:
    /// [`Self::own_ends`], and with [`Self::own_speeds`] each state's.
    ///
    /// # Errors
    /// Those of [`crate::extend_polars::own_ends`].
    pub fn carried_on(
        &mut self,
        model: (&AvlFile, &Mesh),
        polars: (&SpanPolars, &[SideFlap]),
        reynolds: &[f64],
        at: (f64, &[f64]),
    ) -> Result<(), String> {
        let ends = |over: f64| {
            let re: Vec<f64> = reynolds.iter().map(|re| re * over).collect();
            let mach = polar_mach(polars.0, at.0, over);
            crate::extend_polars::own_ends(model, polars, &re, (mach, at.1))
        };
        self.own_ends = Some(ends(1.0)?);
        if let Some(own) = &self.own_speeds {
            let there = own.over.iter().map(|over| ends(over.unwrap_or(1.0)));
            self.own_ends_there = there.collect::<Result<_, _>>()?;
        }
        Ok(())
    }

    /// What [`Self::own_speeds`] are, for stderr (T4005); `None` without them,
    /// and where no state lifts.
    #[must_use]
    pub fn own_speed_line(&self) -> Option<String> {
        let own = self.own_speeds.as_ref()?;
        let states = (0..own.over.len()).filter_map(|k| Some((own.at(k)?, k)));
        let states: Vec<(f64, usize)> = states.collect();
        let least = *states.iter().min_by(|a, b| a.0.total_cmp(&b.0))?;
        let most = *states.iter().max_by(|a, b| a.0.total_cmp(&b.0))?;
        let at = |(speed, k): (f64, usize)| {
            let alpha = self.sweep.points[k].alpha.to_degrees();
            format!(
                "{} at alpha {alpha:.4} deg",
                volar_io::text::six_digits(speed)
            )
        };
        let others = self.sweep.points.len() - self.failed() - states.len();
        let rest = match others {
            0 => String::new(),
            1 => format!(
                "; the state without lift at the run case's {}",
                own.velocity
            ),
            n => format!(
                "; the {n} states without lift at the run case's {}",
                own.velocity
            ),
        };
        let from = match least == most {
            true => at(least),
            false => format!("from {} to {}", at(least), at(most)),
        };
        Some(format!(
            "polars read at each state's own speed, {from}{rest}"
        ))
    }

    /// The angle where stall starts (radians) and the strip (from 0) it
    /// starts on, as [`Self::json`]'s `onset`: the sweep's own first stalled
    /// state where none nearer solves; `None` when no state is stalled.
    #[must_use]
    pub fn start(&self) -> Option<(f64, usize)> {
        match &self.onset {
            Ok(o) => o.as_ref().map(|o| (o.alpha, o.strip)),
            Err(_) => self.sweep.onset,
        }
    }

    /// The message of the state's error `e`, with its strip's surface and place
    /// (T4023).
    #[must_use]
    pub fn why(&self, e: &DecamberError) -> String {
        e.with_strips(&|i| self.strip_names[i].clone())
    }

    /// The angles of `alphas` (degrees, as swept) without a solution, and the
    /// first one's reason; `None` when every state solved. More than three of
    /// them in a row are given by the first and the last (T4031).
    #[must_use]
    pub fn unsolved(&self, alphas: &[f64]) -> Option<String> {
        let failures = self.sweep.points.iter().enumerate();
        let failures = failures.filter_map(|(k, p)| Some((k, p.solution.as_ref().err()?)));
        let failures: Vec<(usize, &DecamberError)> = failures.collect();
        let (_, why) = failures.first()?;
        let angles = failures.chunk_by(|a, b| a.0 + 1 == b.0).map(|run| {
            let angle = |(k, _): &(usize, _)| alphas[*k].to_string();
            match run {
                [first, _, _, .., last] => format!("{} to {}", angle(first), angle(last)),
                few => few.iter().map(angle).collect::<Vec<_>>().join(", "),
            }
        });
        let angles = angles.collect::<Vec<_>>().join(", ");
        Some(format!("no solution at alpha {angles}: {}", self.why(why)))
    }

    /// [`Self::unsolved`] beside [`Self::held_line`], which has the reason of one
    /// angle: the same reason is not said again, nor that angle alone.
    #[must_use]
    pub fn unsolved_line(&self, alphas: &[f64]) -> Option<String> {
        let line = self.unsolved(alphas)?;
        let Some((_, why)) = self.held_until() else {
            return Some(line);
        };
        match line.strip_suffix(&format!(": {why}")) {
            Some(_) if self.failed() == 1 => None,
            Some(angles) => Some(angles.to_string()),
            None => Some(line),
        }
    }

    /// How many states did not solve.
    #[must_use]
    pub fn failed(&self) -> usize {
        let points = &self.sweep.points;
        points.iter().filter(|p| p.solution.is_err()).count()
    }

    /// Whether a state did not solve because a strip saw an angle past its
    /// polar's end, or would in the nearest solution (T4018), which carrying the polars on would mend (T3550).
    #[must_use]
    pub fn past_polars(&self) -> bool {
        let points = &self.sweep.points;
        let outside = |e: &DecamberError| {
            matches!(
                e,
                DecamberError::OutsidePolar { .. }
                    | DecamberError::NotConverged { past: Some(_), .. }
            )
        };
        let mut errors = points.iter().filter_map(|p| p.solution.as_ref().err());
        self.own_ends.is_none() && errors.any(outside)
    }

    /// Every strip's critical Mach number at the largest lift (T2734), from
    /// its lift there, its thickness ratio `t_over_c` and the technology
    /// factor `kappa`; empty when no state solved.
    #[must_use]
    pub fn criticals_at_clmax(
        &self,
        mesh: &Mesh,
        t_over_c: &[f64],
        kappa: f64,
    ) -> Vec<StripCritical> {
        let top = |cl: &Option<f64>| *cl == self.clmax.map(|(cl, _)| cl);
        let k = self.cl.iter().position(top);
        let Some(Ok(d)) = k.map(|k| &self.sweep.points[k].solution) else {
            return Vec::new();
        };
        strip_critical_rows(mesh, &d.cl, t_over_c, kappa)
    }

    /// The table: a row per angle of `alphas` (degrees, as swept) with the
    /// airplane's lift coefficient `CL` from the decambered strips, the
    /// lattice's own, the strips' profile drag `CDvis` and pitching moment `Cm`, how many strips are
    /// stalled (and [`Self::stalled_down`] in a column after it where any strip of the table is), whether the state continues the branch of the one before (`yes`, or `no` for the nearest solution
    /// found), and the message of a state that did not solve, whose other
    /// cells are empty but for the lattice's lift. [`trim_column`] with
    /// [`Self::trimmed`], [`INDUCED`] with [`Self::cdind`], [`SPEED_POLAR`] with [`Self::speed_polar`], [`OWN_SPEED`] with [`Self::own_speeds`], the columns of [`Self::roll`] and then [`AUTOROTATION`] and [`SPIN_YAW`] come before the message; a
    /// side whose rolls all die out has empty cells, and one whose steady
    /// roll was not found only the rate from which it is driven.
    #[must_use]
    pub fn csv(&self, alphas: &[f64]) -> String {
        use volar_io::text::csv_number;
        let names = self.roll.iter().flat_map(|r| {
            let controls = r.names.iter().map(|n| csv_cell(&control_column(n)));
            let yaw = r.names.iter().map(|n| csv_cell(&yaw_column(n)));
            let roll = std::iter::once(DAMPING.to_string()).chain(controls);
            let yaw = std::iter::once(YAW.to_string()).chain(yaw);
            roll.chain(yaw).chain(YAW_RATE.map(str::to_string))
        });
        let spins = self.spins.iter();
        let names = names.chain(spins.flat_map(|_| {
            std::iter::once(AUTOROTATION)
                .chain(SPIN_YAW)
                .map(str::to_string)
        }));
        let speeds = self.speed_polar.then_some(SPEED_POLAR).into_iter();
        let own = self.own_speeds.iter().map(|_| OWN_SPEED);
        let speeds = speeds.flatten().chain(own);
        let names = speeds.map(str::to_string).chain(names);
        let names = self.cdind.iter().map(|_| INDUCED.to_string()).chain(names);
        let trim = self.trimmed.iter();
        let names = trim
            .map(|t| csv_cell(&trim_column(&t.control)))
            .chain(names);
        let more: String = names.map(|n| format!("{n},")).collect();
        let (start, message) = HEADER.split_at(HEADER.len() - "message".len());
        // T3557: how many are stalled upside down, where any is.
        let down = self.starts_down().is_some();
        let start = match start.split_once("on_branch") {
            Some((before, _)) if down => format!("{before}stalled_down,on_branch,"),
            _ => start.to_string(),
        };
        let mut out = format!("{start}{more}{message}\n");
        for (k, (p, alpha)) in self.sweep.points.iter().zip(alphas).enumerate() {
            let cell = |x: Option<f64>| x.map_or(String::new(), csv_number);
            let (alpha, lattice) = (csv_number(*alpha), csv_number(self.lattice[k]));
            let trim = self.trimmed.iter();
            let trim = trim.map(|t| t.deflections[k]);
            let trim = trim.chain(self.cdind.iter().map(|cd| cd[k]));
            let flown = self.speed_polar.then(|| self.flown(k).unzip());
            let trim = trim.chain(flown.into_iter().flat_map(|(speed, sink)| [speed, sink]));
            let trim = trim.chain(self.own_speeds.iter().map(|own| own.at(k)));
            let trim: String = trim.map(|x| cell(x) + ",").collect();
            let mut more: String =
                self.roll
                    .iter()
                    .fold(String::new(), |_, r| match &r.states[k] {
                        Some(d) => std::iter::once(&d.clp)
                            .chain(&d.controls)
                            .chain(std::iter::once(&d.cnp))
                            .chain(&d.yaw)
                            .chain(&d.yaw_rate)
                            .map(|&x| csv_number(x) + ",")
                            .collect(),
                        None => ",".repeat(2 * (2 + r.controls.len())),
                    });
            if let Some(spins) = &self.spins {
                for side in 0..2 {
                    let search = spins[k].as_ref().map(|s| &s[side]);
                    let rate = search.and_then(|s| s.found.as_ref()).map(|a| a.rate);
                    let from = search.and_then(|s| s.driven_from);
                    for x in [rate, from] {
                        more += &(cell(x) + ",");
                    }
                }
                for side in 0..2 {
                    more += &(cell(self.spin_yaw(k, side)) + ",");
                }
            }
            let solved = self.cl[k].zip(self.cdvis[k]).zip(self.cm[k]);
            let _ = match (&p.solution, solved, self.stalled(k)) {
                (Ok(_), Some(((cl, cd), cm)), Some(stalled)) => {
                    let [cl, cd, cm] = [cl, cd, cm].map(csv_number);
                    let on = if p.on_branch { "yes" } else { "no" };
                    let below = self.stalled_down(k).filter(|_| down);
                    let below = below.map_or(String::new(), |s| format!("{},", s.len()));
                    writeln!(
                        out,
                        "{alpha},{cl},{lattice},{cd},{cm},{},{below}{on},{trim}{more}",
                        stalled.len()
                    )
                }
                (Err(e), ..) => {
                    let message = self.why(e).replace('"', "\"\"");
                    let below = if down { "," } else { "" };
                    writeln!(
                        out,
                        "{alpha},,{lattice},,,,{below},{trim}{more}\"{message}\""
                    )
                }
                _ => unreachable!("a solved state has a lift"),
            };
        }
        out
    }

    /// Strip `i`'s (from 0) name for a reader: its number, its surface and
    /// where it is.
    fn strip(&self, mesh: &Mesh, i: usize) -> String {
        volar_aero::decamber::strip_name(mesh, i)
    }

    /// The strips read outside a polar table, named, and why when the run
    /// case has no velocity, or `None`.
    #[must_use]
    pub fn clamp_note(&self) -> Option<String> {
        let strips: Vec<usize> = self.clamped.iter().map(|j| j + 1).collect();
        (!strips.is_empty()).then(|| {
            let why = if self.no_velocity {
                "; the run case's velocity is 0, so each table is read at its lowest \
                 Reynolds number"
            } else {
                ""
            };
            format!(
                "section polars read past their tables' edges (Reynolds or Mach number on {}){why}",
                strip_runs(&strips)
            )
        })
    }

    /// The strips read outside a polar table at the speeds of `--at-speed`
    /// alone, by speed (T3808), or `None`.
    #[must_use]
    pub fn speed_clamp_note(&self) -> Option<String> {
        let of = |(speed, strips): &(f64, Vec<usize>)| {
            let strips: Vec<usize> = strips.iter().map(|j| j + 1).collect();
            format!("at speed {speed} on {}", strip_runs(&strips))
        };
        let speeds: Vec<String> = self.clamped_at_speed.iter().map(of).collect();
        let numbers = match self.goes_with_mach {
            true => "Reynolds or Mach numbers",
            false => "Reynolds numbers",
        };
        (!speeds.is_empty()).then(|| {
            format!(
                "section polars read past their tables' {numbers} {}",
                speeds.join(", ")
            )
        })
    }

    /// That the largest lift is that of a wing whose strips behind the flaps
    /// stall like the section as drawn (T3768), or `None`.
    #[must_use]
    pub fn bare_flap_note(&self) -> Option<String> {
        let names = self.bare_flaps.join(", ");
        (!names.is_empty()).then(|| {
            format!(
                "the side file has no flap table for {names}: the strips it turns stall as the \
                 section as drawn does, so the largest CL isn't the flapped wing's; see \
                 {WITHOUT_FLAP_TABLE}"
            )
        })
    }

    /// The angles (degrees, `alphas` as swept) where a roll still drives
    /// itself at the end of its search, and why the first one ends there, or
    /// `None`.
    #[must_use]
    pub fn spin_note(&self, alphas: &[f64]) -> Option<String> {
        let states = self.spins.as_ref()?.iter().zip(alphas);
        let mut driven = states.filter_map(|(s, alpha)| {
            let on = |s: &&AutorotationSearch| s.found.is_none() && s.driven_from.is_some();
            Some((alpha, s.as_ref()?.iter().find(on)?))
        });
        let (alpha, first) = driven.next()?;
        let more = match driven.count() {
            0 => String::new(),
            1 => " and at 1 more angle".to_string(),
            n => format!(" and at {n} more angles"),
        };
        let why = first.stopped.as_ref();
        let why = why.map_or_else(|| "the largest rate looked at".to_string(), |e| self.why(e));
        Some(format!(
            "no steady roll found at alpha {alpha} deg{more}, where the roll still drives itself \
             at the search's end: past p'b/2V {:.2}, {why}",
            first.to
        ))
    }

    /// The state (from 0) of the least angle of the sweep from which on a
    /// dropped wing settles at a steady roll at every angle, to one side or the
    /// other (T3417). A state without such a rate, or without a solution, moves it
    /// past that state's angle; `None` when that leaves no angle, or the rolls
    /// were not asked for.
    #[must_use]
    pub fn rolls_from(&self) -> Option<usize> {
        let states = || self.spins.iter().flatten().zip(&self.sweep.points);
        let last = states()
            .filter(|(s, _)| !settles(s))
            .map(|(_, p)| p.alpha)
            .fold(f64::NEG_INFINITY, f64::max);
        states()
            .map(|(_, p)| p.alpha)
            .enumerate()
            .filter(|(_, a)| *a > last)
            .min_by(|(_, a), (_, b)| a.total_cmp(b))
            .map(|(k, _)| k)
    }

    /// The same going down, for a wing that stalls upside down (T3424): the
    /// state of the largest angle of the sweep from which on down every angle
    /// has a steady roll. `None` too where its lift is up, and where no larger
    /// angle is without a roll, as [`Self::rolls_from`] tells of them all.
    #[must_use]
    pub fn rolls_down_from(&self) -> Option<usize> {
        let states = || self.spins.iter().flatten().zip(&self.sweep.points);
        let calm = states().filter(|(s, _)| !settles(s)).map(|(_, p)| p.alpha);
        let first = calm.reduce(f64::min)?;
        states()
            .map(|(_, p)| p.alpha)
            .enumerate()
            .filter(|(k, a)| *a < first && self.cl[*k].is_some_and(|cl| cl < 0.0))
            .max_by(|(j, a), (k, b)| a.total_cmp(b).then(k.cmp(j)))
            .map(|(k, _)| k)
    }

    /// Where past stall a roll drives itself (`Clp` above 0), and then where
    /// each control rolls the other way than below stall (T3708): the least
    /// such angle above the unstalled state nearest to 0, whose signs count as
    /// those below stall. A control with less than a tenth of the strongest
    /// one's roll there is left out. Empty without `--damping`, without a state
    /// where no strip is stalled, and where nothing is reversed. Then the same
    /// going down from that state, at the angles whose lift is down (T3712).
    #[must_use]
    pub fn roll_reversals(&self) -> Vec<RollReversal> {
        let Some(roll) = &self.roll else {
            return Vec::new();
        };
        let alpha = |k: usize| self.sweep.points[k].alpha;
        let calm = |k: &usize| {
            let down = self.stalled_down(*k);
            roll.states[*k].is_some()
                && [self.stalled(*k), down].iter().flatten().all(Vec::is_empty)
        };
        let nearest = (0..roll.states.len()).filter(calm);
        let Some(calm) = nearest.min_by(|a, b| alpha(*a).abs().total_cmp(&alpha(*b).abs())) else {
            return Vec::new();
        };
        let find = |down: bool, name: Option<&str>, reversed: &dyn Fn(&RollDerivatives) -> bool| {
            // How far a state is past the unstalled one, on this side of it.
            let far = |k: usize| (alpha(k) - alpha(calm)) * if down { -1.0 } else { 1.0 };
            let side = |k: usize| far(k) > 0.0 && (!down || self.cl[k].is_some_and(|cl| cl < 0.0));
            let states = roll.states.iter().enumerate();
            let past = states.filter_map(|(k, d)| Some((k, reversed(d.as_ref()?))));
            let past: Vec<(usize, bool)> = past.filter(|(k, _)| side(*k)).collect();
            let there = past.iter().filter(|(_, other)| *other).map(|(k, _)| *k);
            let from = there.min_by(|a, b| far(*a).total_cmp(&far(*b)))?;
            let except = past
                .iter()
                .filter(|(k, other)| far(*k) > far(from) && !other);
            let except = except.count();
            Some(RollReversal {
                control: name.map(str::to_string),
                down,
                from,
                except,
            })
        };
        let below = roll.states[calm].as_ref().expect("a state with a slope");
        let most = below.controls.iter().fold(0.0_f64, |m, c| m.max(c.abs()));
        let rolls = |i: &usize| below.controls[*i].abs() > ROLL_CONTROL * most;
        let side = |down: bool| {
            let controls = (0..below.controls.len()).filter(rolls);
            let controls = controls.filter_map(move |i| {
                let other = |d: &RollDerivatives| d.controls[i] * below.controls[i] < 0.0;
                find(down, Some(&roll.names[i]), &other)
            });
            let damping = find(down, None, &|d| d.clp > 0.0);
            damping.into_iter().chain(controls)
        };
        side(false).chain(side(true)).collect()
    }

    /// [`Self::roll_reversals`] in words, a line each for stderr.
    #[must_use]
    pub fn reversal_lines(&self) -> Vec<String> {
        let line = |r: RollReversal| {
            let what = match &r.control {
                None => "a roll drives itself (Clp above 0)".to_string(),
                Some(name) => format!("{name} rolls the other way than below stall"),
            };
            let from = self.sweep.points[r.from].alpha.to_degrees();
            let (on, further) = if r.down {
                ("on down", "lower")
            } else {
                ("on", "larger")
            };
            let but = match r.except {
                0 => String::new(),
                1 => format!(", but for one {further} angle given"),
                n => format!(", but for {n} {further} angles given"),
            };
            format!("{what} from alpha {from:.4} deg {on}{but}")
        };
        self.roll_reversals().into_iter().map(line).collect()
    }

    /// The fastest steady roll of [`Self::spins`] and its angle, which way its
    /// yawing moment turns the nose (T3721; nothing where it is 0 to the four
    /// digits said),
    /// [`Self::rolls_from`] and [`Self::rolls_down_from`], a line for stderr, `None` when not asked for or
    /// no state solved.
    #[must_use]
    pub fn spin_summary(&self) -> Option<String> {
        let spins = self.spins.as_ref()?;
        self.clmax?;
        let mut fastest: Option<(f64, f64, Option<f64>)> = None;
        let mut driven = false;
        for (k, (s, p)) in spins.iter().zip(&self.sweep.points).enumerate() {
            for (i, side) in s.iter().flatten().enumerate() {
                driven |= side.driven_from.is_some();
                let Some(a) = &side.found else { continue };
                let rate = a.rate.abs();
                if fastest.is_none_or(|(most, ..)| rate > most) {
                    // Positive where it turns the nose towards the wing that
                    // falls: with the lift down, that is the one that rises
                    // in the airplane's own axes.
                    let falls = a.rate.signum() * self.cl[k].map_or(1.0, f64::signum);
                    let into = self.spin_yaw(k, i).map(|yaw| yaw * falls);
                    fastest = Some((rate, p.alpha, into));
                }
            }
        }
        Some(match fastest {
            Some((rate, alpha, into)) => {
                let at = |k: usize| self.sweep.points[k].alpha.to_degrees();
                let on = self.rolls_from();
                let on = on.map(|k| format!("from alpha {:.4} deg on", at(k)));
                let down = self.rolls_down_from();
                let down = down.map(|k| format!("from alpha {:.4} deg down", at(k)));
                let ways: Vec<String> = on.into_iter().chain(down).collect();
                let from = match ways[..] {
                    [] => String::new(),
                    _ => format!(", and at every angle given {}", ways.join(" and ")),
                };
                let into = into.filter(|yaw| yaw.abs() >= 5e-5);
                let nose = into.map_or(String::new(), |yaw| {
                    let way = if yaw > 0.0 { "towards" } else { "away from" };
                    let size = yaw.abs();
                    format!(" (its yawing moment, {size:.4}, turns the nose {way} that wing)")
                });
                format!(
                    "a dropped wing keeps rolling at a p'b/2V of up to {rate:.4}, at alpha \
                     {:.4} deg{nose}{from}",
                    alpha.to_degrees()
                )
            }
            None if driven => {
                "a dropped wing drives its roll on, but no rate where it settles was found"
                    .to_string()
            }
            None => "a dropped wing's roll dies out at the angles given".to_string(),
        })
    }

    /// The control that holds the moment at zero and its deflection (degrees)
    /// at the state of the angle `alpha` (radians, one of the sweep's).
    fn trim_at(&self, alpha: f64) -> Option<(&str, f64)> {
        let trimmed = self.trimmed.as_ref()?;
        let largest = |k: &usize| self.cl[*k] == self.clmax.map(|(cl, _)| cl);
        let at = |k: &usize| self.sweep.points[*k].alpha == alpha && largest(k);
        let k = (0..self.cl.len()).find(at)?;
        Some((&trimmed.control, trimmed.deflections[k]?))
    }

    /// What the control does between its stops: `None` without stops, and
    /// `Some(None)` where no state solved with a deflection between them
    /// (T3480).
    #[must_use]
    pub fn within_stops(&self) -> Option<Option<WithinStops>> {
        self.trimmed.as_ref()?.stops?;
        Some(self.held_about_the_largest())
    }

    /// The state (from 0) with the largest lift that the control holds
    /// ([`Self::held_lift`]), and that lift.
    fn most_held(&self) -> Option<(usize, f64)> {
        let mut top: Option<(usize, f64)> = None;
        for k in 0..self.cl.len() {
            if let Some(cl) = self.held_lift(k)
                && top.is_none_or(|(_, most)| cl > most)
            {
                top = Some((k, cl));
            }
        }
        top
    }

    /// [`Self::most_held`] and the states about it that the control holds;
    /// `None` where it holds none.
    fn held_about_the_largest(&self) -> Option<WithinStops> {
        let held = |k: usize| self.held_lift(k);
        let (k, cl) = self.most_held()?;
        let first = (0..=k).rev().take_while(|&i| held(i).is_some()).last();
        let last = (k..self.cl.len()).take_while(|&i| held(i).is_some()).last();
        Some(WithinStops {
            clmax: (cl, self.sweep.points[k].alpha),
            states: (first.unwrap_or(k), last.unwrap_or(k)),
        })
    }

    /// Without stops, where the control holds the moment about the largest
    /// lift, and why not at the next angle (T3530): the states (from 0) `(first,
    /// last, next)` and the reason. The next one is what follows them or, where
    /// the sweep ends with them, what comes before the first. `None` where it
    /// holds every state, or none.
    fn held_until(&self) -> Option<((usize, usize, usize), String)> {
        self.trimmed.as_ref().filter(|t| t.stops.is_none())?;
        let (first, last) = self.held_about_the_largest()?.states;
        let next = [Some(last + 1), first.checked_sub(1)];
        let next = next.into_iter().flatten().find(|k| *k < self.cl.len())?;
        let why = self.sweep.points[next].solution.as_ref().err()?;
        Some(((first, last, next), self.why(why)))
    }

    /// Where the control holds the moment and why not further, in words, for stderr
    /// (T3530); `None` with stops, or where it holds every state, or none.
    #[must_use]
    pub fn held_line(&self) -> Option<String> {
        let ((first, last, next), why) = self.held_until()?;
        let trimmed = self.trimmed.as_ref()?;
        let at = |k: usize| self.sweep.points[k].alpha.to_degrees();
        let held = if first == last {
            format!("at alpha {:.4} deg", at(first))
        } else {
            format!("from alpha {:.4} to {:.4} deg", at(first), at(last))
        };
        Some(format!(
            "{} holds the pitching moment at zero {held}; at {:.4} deg: {why}",
            trimmed.control,
            at(next)
        ))
    }

    /// The other deflection that holds the moment with more lift, in words, for
    /// stderr (T3539).
    #[must_use]
    pub fn other_line(&self) -> Option<String> {
        let trimmed = self.trimmed.as_ref()?;
        let other = trimmed.other?;
        let alpha = self.sweep.points[other.state].alpha.to_degrees();
        Some(format!(
            "at alpha {alpha:.4} deg {} also holds the moment at {:.4} deg, with a CL of {:.5} \
             instead of {:.5}: a sweep that begins there, from a run case with that deflection, \
             follows it",
            trimmed.control, other.deflection, other.cl, self.cl[other.state]?
        ))
    }

    /// The lift coefficient of the state `k` (from 0) if the control holds it,
    /// between its stops where they are given.
    fn held_lift(&self, k: usize) -> Option<f64> {
        let trimmed = self.trimmed.as_ref()?;
        let at = trimmed.deflections[k]?;
        let held = (trimmed.stops).is_none_or(|(least, most)| (least..=most).contains(&at));
        held.then_some(self.cl[k]?)
    }

    /// [`Self::within_stops`] in words, for stderr.
    fn stops_line(&self) -> Option<String> {
        let within = self.within_stops()?;
        let trimmed = self.trimmed.as_ref()?;
        let (least, most) = trimmed.stops?;
        let name = &trimmed.control;
        let stops = format!("its stops at {least} and {most} deg");
        let Some(WithinStops { clmax, states }) = within else {
            return Some(format!(
                "at no angle given does {name} hold the moment within {stops}"
            ));
        };
        let at = |k: usize| self.sweep.points[k].alpha.to_degrees();
        let where_ = match states {
            (0, last) if last + 1 == self.cl.len() => "at every angle given".to_string(),
            (first, last) if first == last => format!("at alpha {:.4} deg", at(first)),
            (first, last) => format!("from alpha {:.4} to {:.4} deg", at(first), at(last)),
        };
        Some(format!(
            "{name} stays within {stops} {where_}; the largest CL that it holds there is {:.5} \
             at alpha {:.4} deg",
            clmax.0,
            clmax.1.to_degrees()
        ))
    }

    /// The angles (radians) of [`StallWanted::refine`]: from the last one given
    /// below the peak with no strip stalled, or else from the first below it,
    /// up in steps of 0.05 degrees, whole multiples of it, to the first one
    /// given a degree or more past it, and no more than 5. A state below stall
    /// has one solution, so they are the same whatever the steps given, as far
    /// as those tell where the peak is. `None` without an angle on both ends.
    #[must_use]
    pub fn fine_angles(&self) -> Option<Vec<f64>> {
        let (_, peak) = self.first_peak.or(self.clmax)?;
        self.fine_about(peak, None)
    }

    /// [`Self::fine_angles`] about the largest lift that the control holds
    /// between its stops (T3491), but up to the next angle given where it does
    /// not hold the moment so there, however far that is: the control reaches
    /// a stop between the two. Where it holds the moment so at no angle given,
    /// but its deflections at two of them, one after the other, lie on either
    /// side of the stops, up to the higher of these (T3497): the two with the
    /// largest lift. `None` without stops or such states.
    #[must_use]
    pub fn fine_angles_within_stops(&self) -> Option<Vec<f64>> {
        let Some(WithinStops { clmax, .. }) = self.within_stops()? else {
            let to = self.passes_stops()?;
            return self.fine_about(to, Some(to));
        };
        let (_, peak) = clmax;
        let given = self.sweep.points.iter().map(|p| p.alpha).enumerate();
        let past = given.filter(|(_, a)| *a > peak);
        let next = past.min_by(|a, b| a.1.total_cmp(&b.1));
        let next = next.filter(|(k, _)| self.held_lift(*k).is_none());
        self.fine_about(peak, next.map(|(_, a)| a))
    }

    /// The higher angle (radians) of the two states, one after the other, with
    /// a deflection of the control below its stops at one and above them at the
    /// other; of several such pairs that with the largest lift.
    fn passes_stops(&self) -> Option<f64> {
        let trimmed = self.trimmed.as_ref()?;
        let (least, most) = trimmed.stops?;
        let mut top: Option<(f64, f64)> = None;
        for k in 1..self.cl.len() {
            let both = |of: &[Option<f64>]| Some((of[k - 1]?, of[k]?));
            if let Some((a, b)) = both(&trimmed.deflections)
                && let Some((before, after)) = both(&self.cl)
                && (a.min(b) < least && a.max(b) > most)
                && top.is_none_or(|(cl, _)| before.max(after) > cl)
            {
                let at = |k: usize| self.sweep.points[k].alpha;
                top = Some((before.max(after), at(k - 1).max(at(k))));
            }
        }
        top.map(|(_, to)| to)
    }

    /// The angles of [`Self::fine_angles`] about `peak`, or up to `until`.
    fn fine_about(&self, peak: f64, until: Option<f64>) -> Option<Vec<f64>> {
        self.fine_towards(peak, until, false)
    }

    /// Those about [`Self::clmin`] (T3560), from the smallest angle given above
    /// it with no strip stalled upside down on down, else as
    /// [`Self::fine_angles`]. `None` without that least lift.
    #[must_use]
    pub fn fine_angles_down(&self) -> Option<Vec<f64>> {
        let least = self.sweep.points[self.clmin()?].alpha;
        let angles = self.fine_towards(-least, None, true)?;
        Some(angles.iter().map(|a| -a).collect())
    }

    /// Those about [`Self::best_glide`] (T3735), as [`Self::fine_angles`]
    /// about the largest lift. `None` without that glide, or at an end of the
    /// angles given.
    #[must_use]
    pub fn fine_angles_glide(&self) -> Option<Vec<f64>> {
        let (k, _, end) = self.best_glide()?;
        end.is_none()
            .then(|| self.fine_about(self.sweep.points[k].alpha, None))?
    }

    /// Those about [`Self::least_sink`] (T3989), as
    /// [`Self::fine_angles_glide`].
    #[must_use]
    pub fn fine_angles_sink(&self) -> Option<Vec<f64>> {
        let least = self.least_sink().filter(|least| least.end.is_none())?;
        self.fine_about(self.sweep.points[least.state].alpha, None)
    }

    /// Whether no strip is stalled at state `k`, upside down with `down`;
    /// `None` for one that did not solve.
    fn none_stalled(&self, k: usize, down: bool) -> Option<bool> {
        let strips = if down {
            self.stalled_down(k)
        } else {
            self.stalled(k)
        };
        strips.map(|s| s.is_empty())
    }

    /// [`Self::fine_about`]; with `down` all angles are the negative ones, for
    /// a stall upside down.
    fn fine_towards(&self, peak: f64, until: Option<f64>, down: bool) -> Option<Vec<f64>> {
        let way = if down { -1.0 } else { 1.0 };
        let given = || self.sweep.points.iter().map(|p| way * p.alpha);
        let below = |whole: bool| {
            let states = given().enumerate().filter(move |(k, a)| {
                *a < peak
                    && self
                        .none_stalled(*k, down)
                        .is_some_and(|none| !whole || none)
            });
            states.map(|(_, a)| a)
        };
        let from = below(true).reduce(f64::max);
        let from = from.or_else(|| below(false).reduce(f64::min));
        let from = from.unwrap_or(peak);
        let past = given().filter(|a| *a >= peak + 1f64.to_radians() - 1e-12);
        let to = past.reduce(f64::min);
        let to = to.or_else(|| given().reduce(f64::max))?;
        let to = until.unwrap_or(to.min(peak + 5f64.to_radians()));
        if from >= to {
            return None;
        }
        let between = between_angles(from, to, REFINED_PER_DEGREE);
        Some([from].into_iter().chain(between).chain([to]).collect())
    }

    /// The state of the least lift of a wing that stalls upside down (T3424):
    /// below zero, at a smaller angle than the largest lift, and with a solved
    /// state at an angle smaller still, where the lift is up again. `None` for
    /// a sweep that goes no further than to its least lift.
    #[must_use]
    pub fn clmin(&self) -> Option<usize> {
        let (_, top) = self.clmax?;
        let solved = || {
            let states = self.cl.iter().zip(&self.sweep.points).enumerate();
            states.filter_map(|(k, (cl, p))| Some((k, (*cl)?, p.alpha)))
        };
        let (k, cl, at) = solved().reduce(|a, b| if b.1 < a.1 { b } else { a })?;
        let past = solved().any(|(_, more, a)| a < at && more > cl);
        (cl < 0.0 && at < top && past).then_some(k)
    }

    /// The best glide with `--induced-drag` (T3734): the state of the largest
    /// `CL / (CDvis + CDind)` above zero, [`Self::other_drag`] added to the
    /// drag, the first of equal ones, that number,
    /// and which end of the angles given it is at, as [`Self::clmax_at_end`]
    /// says it. `None` without the drag or a state that lifts: a flat wing's
    /// rounding noise at 0 degrees is no lift.
    #[must_use]
    pub fn best_glide(&self) -> Option<(usize, f64, Option<&'static str>)> {
        let (k, glide) = (self.glides()).reduce(|a, b| if b.1 > a.1 { b } else { a })?;
        Some((k, glide, self.end_of(self.sweep.points[k].alpha)))
    }

    /// The states that lift, each with its `CL/CD` (T3734).
    fn glides(&self) -> impl Iterator<Item = (usize, f64)> {
        (0..self.cl.len()).filter_map(|k| Some((k, self.glide(k)?)))
    }

    /// The `CL/CD` of state `k`; `None` where it does not lift.
    fn glide(&self, k: usize) -> Option<f64> {
        let cdind = self.cdind.as_ref()?[k]?;
        let drag = self.cdvis[k]? + cdind + self.other_drag.unwrap_or(0.0);
        let cl = self.cl[k].filter(|cl| *cl > LIFTS)?;
        (drag > 0.0).then_some(cl / drag)
    }

    /// The speed of the steady glide of state `k` and how fast it sinks
    /// ([`Self::glide_speed`]); `None` where it does not lift.
    #[must_use]
    pub fn flown(&self, k: usize) -> Option<(f64, f64)> {
        self.glide_speed(self.cl[k]?, self.glide(k)?)
    }

    /// The steady glide that loses height the most slowly (T3984), of the
    /// states of [`Self::best_glide`]: the first of equal ones. `None` without
    /// a weight ([`Self::unit_lift_speed`]) too.
    #[must_use]
    pub fn least_sink(&self) -> Option<LeastSink> {
        let sinks = self.glides().filter_map(|(k, glide)| {
            let (speed, sink) = self.flown(k)?;
            Some(LeastSink {
                state: k,
                glide,
                speed,
                sink,
                end: self.end_of(self.sweep.points[k].alpha),
            })
        });
        sinks.reduce(|a, b| if b.sink < a.sink { b } else { a })
    }

    /// The speed of a steady glide of `CL/CD` `glide` at the lift coefficient
    /// `cl`, and how fast it sinks (T3981): lift and drag together carry the
    /// weight, on a path `atan(CD/CL)` steep. `None` without a weight.
    #[must_use]
    pub fn glide_speed(&self, cl: f64, glide: f64) -> Option<(f64, f64)> {
        Some(glide_speed(self.unit_lift_speed?, cl, glide))
    }

    /// The JSON of a glide in fine steps with its [`Self::glide_speed`].
    fn refined_json(&self, r: &RefinedGlide) -> Value {
        let mut v = r.json();
        if let Some((speed, sink)) = self.glide_speed(r.cl, r.best.0) {
            v["speed"] = number(speed);
            v["sink"] = number(sink);
        }
        v
    }

    /// With `--at-cl` a line for each of its lifts (T3749) and with
    /// `--at-speed` one for each of its speeds (T3788), for stderr.
    pub fn at_cl_lines(&self) -> impl Iterator<Item = String> {
        let control = self.trimmed.as_ref().map(|t| &t.control[..]);
        let all = self.at_cl.iter().chain(&self.at_speed);
        all.map(move |at| at.line(control))
    }

    /// With `--induced-drag` the line of [`Self::best_glide`] (T3734), for
    /// stderr, that of [`Self::refined_glide`] (T3735), the better one's speed
    /// ([`Self::glide_speed`]), those of [`Self::least_sink`] and
    /// [`Self::refined_sink`], and one for [`Self::left_out_cdo`].
    #[must_use]
    pub fn glide_lines(&self) -> Vec<String> {
        let Some((k, glide, end)) = self.best_glide() else {
            return Vec::new();
        };
        let held_by = |deg: Option<f64>| {
            let t = self.trimmed.as_ref()?;
            Some(format!(", held by {} {:.4} deg", t.control, deg?))
        };
        let held = self
            .trimmed
            .as_ref()
            .and_then(|t| held_by(t.deflections[k]));
        let end = end.map(|end| {
            let beyond = beyond(end);
            format!(", at the {end} angle given: it may be better {beyond}")
        });
        let other = (self.other_drag).map(|cd| {
            format!(
                ", with a CD of {} for what has no strips",
                volar_io::text::six_digits(cd)
            )
        });
        let mut lines = vec![format!(
            "best glide CL/CD {glide:.2} at alpha {:.4} deg{}{}{}{}",
            self.sweep.points[k].alpha.to_degrees(),
            held.unwrap_or_default(),
            other.unwrap_or_default(),
            end.unwrap_or_default(),
            self.beside_words(k)
        )];
        lines.extend(self.refined_glide.map(|r| {
            let late = if r.stalled { LATE } else { "" };
            format!(
                "in steps of 0.05 deg from alpha {:.4} to {:.4} deg the best glide CL/CD is \
                 {:.2} at {:.4} deg{}{late}",
                r.range.0.to_degrees(),
                r.range.1.to_degrees(),
                r.best.0,
                r.best.1.to_degrees(),
                held_by(r.trim).unwrap_or_default()
            )
        }));
        let (cl, glide) = match self.refined_glide {
            Some(r) => (Some(r.cl), r.best.0),
            None => (self.cl[k], glide),
        };
        let flown = cl.and_then(|cl| self.glide_speed(cl, glide));
        lines.extend(flown.map(|(speed, sink)| {
            let [speed, sink] = [speed, sink].map(volar_io::text::six_digits);
            format!(
                "the run case's weight flies that best glide at speed {speed} and sinks at {sink}"
            )
        }));
        lines.extend(self.least_sink().map(|least| {
            let [speed, sink] = [least.speed, least.sink].map(volar_io::text::six_digits);
            let end = least.end.map(|end| {
                let beyond = beyond(end);
                format!(", at the {end} angle given: it may be less {beyond}")
            });
            format!(
                "it stays up longest at speed {speed}, sinking at {sink} at alpha {:.4} deg{}{}",
                self.sweep.points[least.state].alpha.to_degrees(),
                end.unwrap_or_default(),
                self.beside_words(least.state)
            )
        }));
        lines.extend(self.refined_sink.and_then(|r| {
            let (speed, sink) = self.glide_speed(r.cl, r.best.0)?;
            let [speed, sink] = [speed, sink].map(volar_io::text::six_digits);
            let late = if r.stalled { LATE } else { "" };
            Some(format!(
                "in steps of 0.05 deg from alpha {:.4} to {:.4} deg it stays up longest at speed \
                 {speed}, sinking at {sink} at {:.4} deg{}{late}",
                r.range.0.to_degrees(),
                r.range.1.to_degrees(),
                r.best.1.to_degrees(),
                held_by(r.trim).unwrap_or_default()
            ))
        }));
        lines.extend(self.left_out_line());
        lines
    }

    /// The line of [`Self::left_out_cdo`], the last of [`Self::glide_lines`]
    /// where there is a glide.
    pub(crate) fn left_out_line(&self) -> Option<String> {
        self.left_out_cdo.map(|cd| {
            format!(
                "the run case's CDo of {} is not counted in the best glide: --other-drag counts it",
                volar_io::text::six_digits(cd)
            )
        })
    }

    /// Which end of the angles given `at` is, the `"least"`, the `"largest"`
    /// or the `"only"` one; `None` between them.
    fn end_of(&self, at: f64) -> Option<&'static str> {
        let angles = || self.sweep.points.iter().map(|p| p.alpha);
        match (angles().all(|a| a >= at), angles().all(|a| a <= at)) {
            (true, true) => Some("only"),
            (true, false) => Some("least"),
            (false, true) => Some("largest"),
            (false, false) => None,
        }
    }

    /// On which side of state `k` the next of the angles given has no
    /// solution (T4032): `"below"`, `"above"` or `"both"`, so that what is
    /// best at `k` may be better there; `None` where both have one or are not.
    #[must_use]
    pub fn unsolved_beside(&self, k: usize) -> Option<&'static str> {
        let points = &self.sweep.points;
        let at = points[k].alpha;
        let solved = |next: Option<f64>| {
            next.is_none_or(|a| points.iter().any(|p| p.alpha == a && p.solution.is_ok()))
        };
        let angles = || points.iter().map(|p| p.alpha);
        let below = angles().filter(|a| *a < at).reduce(f64::max);
        let above = angles().filter(|a| *a > at).reduce(f64::min);
        match (solved(below), solved(above)) {
            (true, true) => None,
            (false, true) => Some("below"),
            (true, false) => Some("above"),
            (false, false) => Some("both"),
        }
    }

    /// The words for [`Self::unsolved_beside`] after what is best at state `k`;
    /// empty without.
    fn beside_words(&self, k: usize) -> String {
        let side = match self.unsolved_beside(k) {
            None => return String::new(),
            Some("both") => "on either side",
            Some(side) => side,
        };
        format!(", with no solution at the next angle {side}")
    }

    /// Which of the angles given the largest lift is at when it is the
    /// `"least"` or the `"largest"` of them, or the `"only"` one, so that the
    /// lift may be larger beyond (T3485). `None` with a peak at the stall
    /// before it: the lift is a flat plate's there.
    #[must_use]
    pub fn clmax_at_end(&self) -> Option<&'static str> {
        let (_, at) = self.clmax.filter(|_| self.first_peak.is_none())?;
        self.end_of(at)
    }

    /// The largest lift and where stall starts, a line each, for stderr.
    #[must_use]
    pub fn summary(&self, mesh: &Mesh) -> Vec<String> {
        let mut out = Vec::new();
        out.push(match self.clmax {
            Some((cl, a)) => {
                let trim = self.trim_at(a).map_or(String::new(), |(name, deflection)| {
                    format!(", held by {name} {deflection:.4} deg")
                });
                let first = self.first_peak.map_or(String::new(), |(cl, a)| {
                    let a = a.to_degrees();
                    format!(", after a first peak of {cl:.5} at {a:.4} deg")
                });
                // Past a first peak the lift is a flat plate's there.
                let k = self.sweep.points.iter().position(|p| p.alpha == a);
                let beside = (k.filter(|_| self.first_peak.is_none()))
                    .map_or(String::new(), |k| self.beside_words(k));
                format!(
                    "largest CL {cl:.5} at alpha {:.4} deg{trim}{beside}{first}",
                    a.to_degrees()
                )
            }
            None => "no state solved".to_string(),
        });
        let fine = |r: Refined| {
            let what = match r.of {
                "first_peak" => "first peak",
                "CLmin" => "least CL",
                _ => "largest CL",
            };
            let trim = (self.trimmed.as_ref().zip(r.trim)).map_or(String::new(), |(t, deg)| {
                format!(", held by {} {deg:.4} deg", t.control)
            });
            let late = r.late();
            format!(
                "in steps of 0.05 deg from alpha {:.4} to {:.4} deg the {what} is {:.5} at \
                 {:.4} deg{trim}{late}",
                r.range.0.to_degrees(),
                r.range.1.to_degrees(),
                r.cl.0,
                r.cl.1.to_degrees()
            )
        };
        out.extend(self.refined.map(fine));
        out.extend(self.clmax_at_end().map(|end| {
            let beyond = beyond(end);
            format!("the largest CL is at the {end} angle given and may be larger {beyond}")
        }));
        let clmin = self.clmin();
        out.extend(clmin.map(|k| {
            let held = (self.trimmed.as_ref()).and_then(|t| {
                Some(format!(
                    ", held by {} {:.4} deg",
                    t.control, t.deflections[k]?
                ))
            });
            format!(
                "the wing stalls upside down: least CL {:.5} at alpha {:.4} deg{}",
                self.cl[k].unwrap_or(f64::NAN),
                self.sweep.points[k].alpha.to_degrees(),
                held.unwrap_or_default()
            )
        }));
        out.extend(self.refined_least.map(fine));
        let down = self.starts_down();
        out.push(match (&self.onset, self.sweep.onset) {
            (Ok(Some(o)), _) => {
                let (alpha, strip) = (o.alpha.to_degrees(), self.strip(mesh, o.strip));
                if o.below.is_some() {
                    format!("stall starts at alpha {alpha:.4} deg, on {strip}")
                } else {
                    format!(
                        "stalled from the first state on, alpha {alpha:.4} deg, most on {strip}"
                    )
                }
            }
            (Err(e), Some((a, i))) => format!(
                "stall starts below alpha {:.4} deg, on {}; no state nearer solves: {e}",
                a.to_degrees(),
                self.strip(mesh, i)
            ),
            _ if self.clmax.is_none() => return out,
            _ if clmin.is_some() || down.is_some() => {
                "no strip passes its polar's largest lift at the angles given".to_string()
            }
            _ => "no strip stalls at the angles given".to_string(),
        });
        out.extend(down.map(|(o, message)| {
            let (alpha, strip) = (o.alpha.to_degrees(), self.strip(mesh, o.strip));
            match (message, o.below) {
                (Some(e), _) => format!(
                    "a stall upside down starts before alpha {alpha:.4} deg, on {strip}; no state \
                     nearer solves: {e}"
                ),
                (None, Some(_)) => {
                    format!("a stall upside down starts at alpha {alpha:.4} deg, on {strip}")
                }
                (None, None) => format!(
                    "stalled upside down from the first state on, alpha {alpha:.4} deg, most on \
                     {strip}"
                ),
            }
        }));
        out.extend(self.stops_line());
        out.extend(self.held_line());
        out.extend(self.other_line());
        out.extend(self.trimmed.as_ref().and_then(|t| {
            let r = t.refined?;
            let name = &t.control;
            Some(format!(
                "in steps of 0.05 deg from alpha {:.4} to {:.4} deg, and of 0.01 to a stop, the \
                 largest CL that {name} holds within its stops is {:.5} at {:.4} deg, held by \
                 {name} {:.4} deg{}",
                r.range.0.to_degrees(),
                r.range.1.to_degrees(),
                r.cl.0,
                r.cl.1.to_degrees(),
                r.trim?,
                r.late()
            ))
        }));
        out.extend(self.made_up_line());
        out
    }

    /// Which states rest on made-up polars ([`Self::made_up`]), and whether
    /// that of the largest lift does (T3472); `None` for polars as they are.
    fn made_up_line(&self) -> Option<String> {
        self.own_ends.as_ref()?;
        let states: Vec<(f64, usize, bool)> = (self.sweep.points.iter().enumerate())
            .filter_map(|(k, p)| {
                let strips = self.made_up(k)?.len();
                let largest = self.clmax == self.cl[k].map(|cl| (cl, p.alpha));
                (strips > 0).then_some((p.alpha.to_degrees(), strips, largest))
            })
            .collect();
        let Some(&(first, ..)) = states.first() else {
            return Some("no state sees an angle past the polars' own ends".to_string());
        };
        let of = |f: fn(f64, f64) -> f64| states.iter().map(|s| s.0).fold(first, f);
        let (least, most) = (of(f64::min), of(f64::max));
        let strips = states.iter().map(|s| s.1).max().unwrap_or(0);
        let at = match least == most {
            true => format!("at alpha {least:.4} deg"),
            false => format!("between alpha {least:.4} and {most:.4} deg"),
        };
        let states_rest = if states.len() == 1 {
            "state rests"
        } else {
            "states rest"
        };
        let largest = match states.iter().any(|s| s.2) {
            true => "; the largest CL is one of them",
            false => "",
        };
        let s = if strips == 1 { "" } else { "s" };
        Some(format!(
            "{} {states_rest} on made-up polars, {at}, on up to {strips} strip{s}{largest}",
            states.len()
        ))
    }

    /// The table's parts of the JSON: `points`, `CLmax` and `onset`, with the
    /// roll damping `roll_reversals` ([`Self::roll_reversals`]; those of a stall
    /// upside down, where there are any, in `roll_reversals_down`), and with
    /// the steady rolls `autorotation_from` ([`Self::rolls_from`]); angles in
    /// degrees, `alphas` as swept.
    #[must_use]
    pub fn json(&self, mesh: &Mesh, alphas: &[f64]) -> Value {
        let down = self.starts_down();
        // The angle as it was given, for the one of a state.
        let given = |a: f64| {
            let k = self.sweep.points.iter().position(|p| p.alpha == a)?;
            Some(number(alphas[k]))
        };
        let points: Vec<Value> = self
            .sweep
            .points
            .iter()
            .zip(alphas)
            .enumerate()
            .map(|(k, (p, alpha))| {
                let mut point = json!({
                    "alpha": number(*alpha),
                    "CL": self.cl[k].map(number),
                    "CL_lattice": number(self.lattice[k]),
                    "CDvis": self.cdvis[k].map(number),
                    "Cm": self.cm[k].map(number),
                    "stalled": self.stalled(k),
                    "on_branch": p.solution.is_ok().then_some(p.on_branch),
                    // T4035: that of a later angle where it comes back from it.
                    "from": p.from.filter(|_| p.solution.is_ok()).and_then(given),
                    "warning": p.warning,
                    "message": p.solution.as_ref().err().map(|e| self.why(e)),
                });
                if down.is_some() {
                    point["stalled_down"] = json!(self.stalled_down(k));
                }
                if self.own_ends.is_some() {
                    point["made_up"] = json!(self.made_up(k));
                }
                if let Some(t) = &self.trimmed {
                    point["trim"] = json!(t.deflections[k].map(number));
                }
                if let Some(r) = &self.roll {
                    let d = r.states[k].as_ref();
                    point["Clp"] = json!(d.map(|d| number(d.clp)));
                    point["Cnp"] = json!(d.map(|d| number(d.cnp)));
                    let by_control = |of: &dyn Fn(&RollDerivatives) -> &Vec<f64>| {
                        let of = |i: usize| json!(d.map(|d| number(of(d)[i])));
                        let controls = r.names.iter().enumerate();
                        let controls = controls.map(|(i, name)| (name.clone(), of(i)));
                        Value::from(controls.collect::<serde_json::Map<_, _>>())
                    };
                    point["Cl_d"] = by_control(&|d| &d.controls);
                    point["Cn_d"] = by_control(&|d| &d.yaw);
                    for (i, name) in YAW_RATE.into_iter().enumerate() {
                        point[name] = json!(d.map(|d| number(d.yaw_rate[i])));
                    }
                }
                if let Some(cd) = &self.cdind {
                    point[INDUCED] = json!(cd[k].map(number));
                }
                if self.speed_polar {
                    let (speed, sink) = self.flown(k).unzip();
                    for (name, x) in SPEED_POLAR.into_iter().zip([speed, sink]) {
                        point[name] = json!(x.map(number));
                    }
                }
                if let Some(own) = &self.own_speeds {
                    point[OWN_SPEED] = json!(own.at(k).map(number));
                }
                if let Some(spins) = &self.spins {
                    let sides = spins[k].as_ref();
                    let faster = self.faster_rolls.as_ref().and_then(|f| f[k].as_ref());
                    let yaw = self.spin_yaw.as_ref().and_then(|y| y[k].as_ref());
                    let side = |i: usize, s| {
                        let yaw = yaw.map_or(&[][..], |y| &y[i]);
                        spin_json(s, faster.map(|f| &f[i]), yaw, |e| self.why(e))
                    };
                    point["autorotation"] = json!(sides.map(|[right, left]| {
                        json!({"right": side(0, right), "left": side(1, left)})
                    }));
                }
                point
            })
            .collect();
        let strip = |i: usize| {
            let s = &mesh.strips[i];
            json!({
                "strip": i + 1,
                "surface": mesh.surfaces[s.surface].name.trim(),
                "y": number(s.le.y),
            })
        };
        let onset = match (&self.onset, self.sweep.onset) {
            (Ok(Some(o)), _) => Some((o.alpha, o.below, o.strip, None)),
            (Err(e), Some((a, i))) => Some((a, None, i, Some(e))),
            _ => None,
        };
        let mut v = json!({
            "points": points,
            "CLmax": self.clmax.map(|(cl, a)| {
                json!({"CL": number(cl), "alpha": number(a.to_degrees())})
            }),
            "onset": onset.map(|(alpha, below, i, message)| {
                json!({
                    "alpha": number(alpha.to_degrees()),
                    "below": below.map(|b| number(b.to_degrees())),
                    "at": strip(i),
                    "message": message,
                })
            }),
        });
        if let Some((o, message)) = down {
            v["onset_down"] = json!({
                "alpha": number(o.alpha.to_degrees()),
                "below": o.below.map(|b| number(b.to_degrees())),
                "at": strip(o.strip),
                "message": message,
            });
        }
        if let Some(r) = self.refined {
            v["refined"] = r.json();
        }
        if let Some(r) = self.refined_least {
            v["refined_least"] = r.json();
        }
        if let Some(end) = self.clmax_at_end() {
            v["CLmax_at_end"] = end.into();
        }
        if self.cdind.is_some() {
            v["best_glide"] = json!(self.best_glide().map(|(k, glide, end)| {
                json!({"CL/CD": number(glide), "alpha": number(alphas[k]), "at_end": end})
            }));
            if let Some(r) = &self.refined_glide {
                v["best_glide"]["refined"] = self.refined_json(r);
            }
            let beside = self.best_glide();
            if let Some(side) = beside.and_then(|(k, ..)| self.unsolved_beside(k)) {
                v["best_glide"]["no_solution"] = side.into();
            }
            let flown = self.best_glide().and_then(|(k, ..)| self.flown(k));
            if let Some((speed, sink)) = flown {
                v["best_glide"]["speed"] = number(speed);
                v["best_glide"]["sink"] = number(sink);
            }
            if let Some(best) = v["best_glide"].as_object_mut() {
                let drags = [
                    ("other_drag", self.other_drag),
                    ("left_out_CDo", self.left_out_cdo),
                ];
                for (key, cd) in drags {
                    if let Some(cd) = cd {
                        best.insert(key.into(), number(cd));
                    }
                }
            }
        }
        if let Some(least) = self.least_sink() {
            v["least_sink"] = json!({
                "sink": number(least.sink),
                "speed": number(least.speed),
                "alpha": number(alphas[least.state]),
                "CL/CD": number(least.glide),
                "at_end": least.end,
            });
            if let Some(r) = &self.refined_sink {
                v["least_sink"]["refined"] = self.refined_json(r);
            }
            if let Some(side) = self.unsolved_beside(least.state) {
                v["least_sink"]["no_solution"] = side.into();
            }
        }
        // One lift is an object, several are a list (T3753).
        for (key, at) in [("at_CL", &self.at_cl), ("at_speed", &self.at_speed)] {
            match &at[..] {
                [] => {}
                [at] => v[key] = at.json(),
                all => v[key] = all.iter().map(AtLift::json).collect(),
            }
        }
        if let Some((cl, a)) = self.first_peak {
            v["first_peak"] = json!({"CL": number(cl), "alpha": number(a.to_degrees())});
        }
        if let Some(note) = self.bare_flap_note() {
            v["no_flap_table"] = json!({"controls": self.bare_flaps, "note": note});
        }
        if let Some(k) = self.clmin() {
            v["CLmin"] = json!({"CL": self.cl[k].map(number), "alpha": number(alphas[k])});
        }
        if let Some(((first, last, next), why)) = self.held_until() {
            let of = |k: usize| number(alphas[k]);
            v["held"] =
                json!({"from": of(first), "to": of(last), "next": of(next), "message": why});
        }
        if let Some(other) = self.trimmed.as_ref().and_then(|t| t.other) {
            v["also_held"] = json!({
                "alpha": number(alphas[other.state]),
                "deflection": number(other.deflection),
                "CL": number(other.cl),
            });
        }
        if let (Some(within), Some((least, most))) = (
            self.within_stops(),
            self.trimmed.as_ref().and_then(|t| t.stops),
        ) {
            let of = |k: usize| number(alphas[k]);
            v["stops"] = json!({
                "min": number(least),
                "max": number(most),
                "CLmax": within.map(|w| {
                    json!({"CL": number(w.clmax.0), "alpha": number(w.clmax.1.to_degrees())})
                }),
                "from": within.map(|w| of(w.states.0)),
                "to": within.map(|w| of(w.states.1)),
            });
            if let Some(r) = self.trimmed.as_ref().and_then(|t| t.refined) {
                v["stops"]["refined"] = r.json();
            }
        }
        if self.roll.is_some() {
            let none = || json!({"Clp": null, "Cl_d": {}});
            v["roll_reversals"] = none();
            for r in self.roll_reversals() {
                let at = json!({"alpha": number(alphas[r.from]), "except": r.except});
                if r.down && v.get("roll_reversals_down").is_none() {
                    v["roll_reversals_down"] = none();
                }
                let side = &mut v[if r.down {
                    "roll_reversals_down"
                } else {
                    "roll_reversals"
                }];
                match r.control {
                    None => side["Clp"] = at,
                    Some(name) => side["Cl_d"][name] = at,
                }
            }
        }
        if self.spins.is_some() {
            v["autorotation_from"] = json!(self.rolls_from().map(|k| number(alphas[k])));
            if let Some(k) = self.rolls_down_from() {
                v["autorotation_down_from"] = number(alphas[k]);
            }
        }
        v
    }
}
