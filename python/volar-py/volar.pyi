# Type stubs for the `volar` module (T1779); names with a leading
# underscore are stub-only types (the dicts' shapes). maturin ships this file and a
# PEP 561 `py.typed` marker in the wheel. tests/test_volar.py checks that
# every public name has a stub here and that every stub is public.

from os import PathLike
from pathlib import Path
from typing import Any, Callable, Iterable, Literal, Mapping, Optional, Protocol, Sequence, TypedDict, Union, overload

import numpy as np
import numpy.typing as npt

_Path = Union[str, PathLike[str]]
_Floats = npt.NDArray[np.float64]
# The control that holds the moment past stall, or it with its stops (degrees).
_Held = Union[str, tuple[str, float, float]]
# Whether a dropped wing's steady roll rates are added, or the faster ones too.
_Rolls = Union[bool, Literal["all"]]
# A dict per state, or a dict of arrays over the states.
_States = Union[Sequence[Mapping[str, object]], Mapping[str, object]]
# Called with the points done and their total (T1583).
_Progress = Callable[[int, int], object]

__version__: str
OUTPUTS: list[str]
RUN_CASE_NAMES: list[str]
MODE_COLUMNS: list[str]
PRINTED_MOMENTS: list[str]
LEVELS: dict[int, str]
REQUIREMENTS: dict[str, str]

# `volar.modes`'s dicts (T2242): `volar modes --json`'s case objects, as
# docs/schema/modes.schema.json describes them.
class _FrequencySummary(TypedDict):
    slowest_gain: float
    peak_gain: float
    peak_frequency: Optional[float]
    bandwidth: Optional[float]

# Only with `washout=T` and with `servo=S`.
class _Lags(TypedDict, total=False):
    washout: float
    servo: float

class _Loop(_Lags):
    state: str
    gain: float

class _GainMargin(TypedDict):
    frequency: float
    factor: float

class _PhaseMargin(TypedDict):
    frequency: float
    degrees: float

class _ClosedLoop(TypedDict):
    stable: bool
    re: float
    im: float

class _LoopMargins(TypedDict):
    frequencies: list[float]
    loop: _Loop
    gain_margins: list[_GainMargin]
    phase_margins: list[_PhaseMargin]
    closed_loop: _ClosedLoop

class _Complex(TypedDict):
    re: float
    im: float

class _Component(TypedDict):
    state: Literal["u", "w", "q", "the", "v", "p", "r", "phi", "x", "y", "z", "psi"]
    re: float
    im: float

class _State(TypedDict):
    alpha: float
    beta: float
    wrot: list[float]
    delcon: list[float]

class _Trimmed(TypedDict):
    state: _State
    outputs: dict[str, float]
    iterations: int

# A strip that read its section polar past the table's edge (T2630), and
# which: `volar trim --polars --json`'s `clamped`.
class _ClampedStrip(TypedDict):
    strip: int
    cl: bool
    reynolds: bool
    mach: bool

# Whose tables the ends of `re_range` read (T2660): the first strip there,
# its surface's name and the sections beside it that have a table.
class _RangeEnd(TypedDict):
    strip: int
    surface: str
    sections: list[int]

class _RangeEnds(TypedDict):
    low: _RangeEnd
    high: _RangeEnd

# The strips past their critical Mach number and those near it, with
# `critical_mach=True` (T2677) or `karman_tsien=True` (T2704).
class _CriticalLists(TypedDict, total=False):
    critical_mach_strips: list[int]
    near_critical_strips: list[int]

class _KarmanKeys(_CriticalLists, total=False):
    karman_tsien: bool

# With `wave_drag=KAPPA` (T2707): the factor, and the wave drag's share of CD.
class _WaveDragKeys(TypedDict, total=False):
    wave_drag: float
    cdw: float

# What a side file's section polars add to a case's dict (T2651; only with
# `polars=`).
class _PolarKeys(_KarmanKeys, _WaveDragKeys, total=False):
    clamped: list[_ClampedStrip]
    re_range: Optional[list[float]]
    re_range_at: Optional[_RangeEnds]
    swept: bool

# The same keys where `polars=` was given.
class _PolarState(_KarmanKeys, _WaveDragKeys):
    clamped: list[_ClampedStrip]
    re_range: Optional[list[float]]
    re_range_at: Optional[_RangeEnds]
    swept: bool

class _PolarTrimmed(_Trimmed, _PolarState): ...

# `Prepared.evaluate`'s dict with `polars=` (T2653).
class _PolarOutputs(_PolarState):
    CL: float
    CD: float
    CY: float
    Cl: float
    Cm: float
    Cn: float
    CLff: float
    CDff: float
    CYff: float
    e: float

# `volar.derivatives`'s dicts (T2624): `volar derivs --json`'s case objects,
# as docs/schema/derivs.schema.json describes them. A control's or design
# variable's dict holds its `name` and its derivatives by AVL's names.
class _DerivativePart(TypedDict):
    name: str
    neutral_point_without: Optional[float]
    kind: Literal["surface", "body"]
    derivatives: dict[str, float]
    controls: list[dict[str, Union[str, float]]]
    designs: list[dict[str, Union[str, float]]]

# Only with `by_surface=True` (T3273).
class _BySurface(TypedDict, total=False):
    by_surface: list[_DerivativePart]

class _CorePair(TypedDict):
    upstream: str
    downstream: str
    height: float
    radius: float

class _WakeCores(TypedDict):
    pairs: list[_CorePair]
    neutral_point: Optional[float]
    static_margin: Optional[float]

# Only with `wake_cores=True`.
class _WithoutCores(TypedDict, total=False):
    wake_cores: _WakeCores

class _TrefftzSlope(TypedDict):
    name: str
    CDff: float
    e: float

class _TrefftzSlopes(TypedDict):
    controls: list[_TrefftzSlope]
    designs: list[_TrefftzSlope]

# Only with `trefftz_slopes=True`.
class _WithTrefftzSlopes(TypedDict, total=False):
    trefftz_slopes: _TrefftzSlopes

class _Turn(TypedDict):
    name: str
    deflection: Optional[float]
    alpha: Optional[float]

class _PerG(TypedDict):
    CL: float
    pitch_rate: float
    controls: list[_Turn]
    maneuver_point: Optional[float]
    maneuver_margin: Optional[float]

# Only with `per_g=True`.
class _WithPerG(TypedDict, total=False):
    per_g: _PerG

class _StabilityDerivatives(_PolarKeys, _BySurface, _WithPerG, _WithoutCores, _WithTrefftzSlopes):
    case: int
    listing: Literal["ST", "SM"]
    derivatives: dict[str, float]
    controls: list[dict[str, Union[str, float]]]
    designs: list[dict[str, Union[str, float]]]
    neutral_point: Optional[float]
    static_margin: Optional[float]
    spiral: Optional[float]

class _BodyDerivatives(_PolarKeys):
    case: int
    listing: Literal["SB"]
    derivatives: dict[str, float]
    controls: list[dict[str, Union[str, float]]]
    designs: list[dict[str, Union[str, float]]]

# `volar.solve`'s dict (T2639): `volar solve --json`'s case object
# (docs/schema/solve.schema.json). `state` and `totals` are dicts by the
# schema's names (`alpha`, `pb/2V`, `CL`, `Cl'`, ...).
class _Deflection(TypedDict):
    name: str
    deflection: float

class _Normalwash(TypedDict):
    surfaces: list[list[float]]
    bodies: list[float]
    onset: list[float]
    controls: list[float]

# "NaN" where the airfoil's outline has no number; `float` reads both.
class _SidePressures(TypedDict):
    lower: list[Union[float, Literal["NaN"]]]
    upper: list[Union[float, Literal["NaN"]]]

class _StripElements(TypedDict, total=False):
    dcp: list[float]
    x_c: list[float]
    # Only with `elements="gamma,force"` (T2693).
    gamma: list[float]
    force: list[list[float]]
    # Only with `elements="normalwash"`.
    normalwash: _Normalwash
    # Only with `elements="pressure"`; None on a model without them.
    pressure: Optional[_SidePressures]
    # Only with `critical_mach=True` (T2677).
    t_c: float
    sweep: float
    mcr: float
    # Only with `polars=`: where the profile drag comes from.
    drag_source: Optional[Literal["polar", "cdcl"]]

class _SolvedStrip(_StripElements):
    number: int
    Xle: float
    Yle: float
    Zle: float
    chord: float
    area: float
    c_cl: float
    ai: float
    cl_norm: float
    cl: float
    cd: float
    cdv: float
    cm_c4: float
    cm_LE: float
    xcp: float

class _SolvedSurface(TypedDict):
    name: str
    chordwise: int
    image_of: Optional[int]
    area: float
    mean_chord: float
    CL: float
    CD: float
    Cm: float
    CY: float
    CY_stability: float
    Cn: float
    Cl: float
    CDv: float
    CL_surface: float
    CD_surface: float
    strips: list[_SolvedStrip]

class _SolvedReference(TypedDict):
    Sref: float
    Cref: float
    Bref: float
    xyz: list[float]

class _TrimStep(TypedDict):
    alpha: float
    beta: float
    wrot: list[float]
    deflections: list[float]
    step: list[float]
    residuals: list[float]
    largest_residual: float

# Only with `critical_mach=True` (T2677).
class _CriticalKeys(TypedDict, total=False):
    kappa: float

class _Estimate(TypedDict):
    mesh: float
    twice: float
    extrapolated: float
    error: float

class _Convergence(TypedDict):
    CL: _Estimate
    CDind: _Estimate

# Only with `convergence=True` (T2825).
class _ConvergenceKey(TypedDict, total=False):
    convergence: _Convergence

class _MovedEstimate(_Estimate):
    name: str

class _TrimConvergence(TypedDict):
    moved: list[_MovedEstimate]
    CL: _Estimate
    CDind: _Estimate

# Only with `trim_convergence=True` (T3767).
class _TrimConvergenceKey(TypedDict, total=False):
    trim_convergence: _TrimConvergence

class _DecamberedStrip(TypedDict):
    strip: int
    cl: float
    cd: Optional[float]
    decambering: Optional[float]
    alpha_eff: Optional[float]
    alpha_stall: Optional[float]
    margin: Optional[float]

# Only with `extend_polars=True` (T3655).
class _DecamberedMadeUp(TypedDict, total=False):
    made_up: list[int]

class _Decambered(_DecamberedMadeUp):
    CL: float
    CDvis: float
    CDind: float
    Cm: float
    stalled: list[int]
    warning: Optional[str]
    strips: list[_DecamberedStrip]

# Only with `decamber=True` (T3640), the second with `whole_angles=True` too.
class _ExtendedPolars(TypedDict):
    above: Optional[float]
    below: Optional[float]
    left: int

# A sweep's stall columns with a flap that has no flap table.
class _NoFlapTable(TypedDict):
    controls: list[str]
    note: str

class _DecamberedKeys(TypedDict, total=False):
    decambered: _Decambered
    whole_angles_decambered: _Decambered
    extended_polars: _ExtendedPolars

# Only with `whole_angles=True` (T3234): the keys of `totals`.
class _WholeAnglesKey(TypedDict, total=False):
    whole_angles: dict[str, Optional[float]]

# Only with `decamber=True` (T3641).
class _WholeAngleTrimStall(TypedDict, total=False):
    decambered: _Decambered

class _WholeAngleTrim(_WholeAngleTrimStall):
    state: dict[str, float]
    controls: list[_Deflection]
    totals: dict[str, Optional[float]]

# Only with `whole_angle_trim=True` (T3246).
class _WholeAngleTrimKey(TypedDict, total=False):
    whole_angle_trim: _WholeAngleTrim

_DownwashSource = TypedDict(
    "_DownwashSource",
    {"surface": str, "from": str, "average": float, "lowest": float, "highest": float},
)

# Only with `elements="normalwash"` (T3258).
class _DownwashKey(TypedDict, total=False):
    downwash: Optional[list[_DownwashSource]]

class _BodyLoading(TypedDict):
    name: str
    dcp: list[list[float]]

# Only with `elements=...` and a model with bodies (T2854).
class _BodiesKey(TypedDict, total=False):
    bodies: list[_BodyLoading]

class _Pair(TypedDict):
    first: Union[float, Literal["NaN", "Infinity", "-Infinity"], None]
    second: Union[float, Literal["NaN", "Infinity", "-Infinity"], None]
    change: Optional[float]

class _NamedPair(_Pair):
    name: str

class _ComparedCase(TypedDict):
    case: int
    configuration: str
    title: str

class _StripCounts(TypedDict):
    first: int
    second: int

class _ComparedStrip(TypedDict):
    Yle: float
    cl: _Pair
    c_cl: _Pair
    cd: _Pair
    cm_c4: _Pair

# Only with `strips=True`, and as many strips in both.
class _ComparedStrips(TypedDict, total=False):
    strips: list[_ComparedStrip]

class _ComparedSurface(_ComparedStrips):
    name: str
    area: _Pair
    CL: _Pair
    CD: _Pair
    CY: _Pair
    Cl: _Pair
    Cm: _Pair
    Cn: _Pair
    CL_surface: _Pair
    strip_counts: _StripCounts

_DownwashPair = TypedDict(
    "_DownwashPair",
    {
        "surface": str,
        "from": str,
        "first": Optional[float],
        "second": Optional[float],
        "change": Optional[float],
    },
)

# Only with both solved with `elements="normalwash"` (T3269).
class _ComparedDownwash(TypedDict, total=False):
    downwash: list[_DownwashPair]

class _Compared(_ComparedDownwash):
    first: _ComparedCase
    second: _ComparedCase
    state: dict[str, _Pair]
    totals: dict[str, _Pair]
    controls: list[_NamedPair]
    designs: list[_NamedPair]
    surfaces: list[_ComparedSurface]
    only_first: list[str]
    only_second: list[str]

# `volar.compare_tables`'s dict: `volar compare --json`'s object of two tables
# without the files' names (docs/schema/compare-tables.schema.json).
class _TableInput(TypedDict):
    name: str
    value: Union[float, str]

class _LargestChange(TypedDict):
    row: int
    at: list[_TableInput]
    first: float
    second: float
    change: float

class _ComparedOutput(TypedDict):
    name: str
    rows: int
    largest: Optional[_LargestChange]

class _ComparedTables(TypedDict):
    rows: int
    inputs: list[str]
    outputs: list[_ComparedOutput]
    failed_in_first: list[int]
    failed_in_second: list[int]
    failed_in_both: list[int]
    only_first: list[str]
    only_second: list[str]

class _Solved(
    _PolarKeys,
    _CriticalKeys,
    _ConvergenceKey,
    _TrimConvergenceKey,
    _DecamberedKeys,
    _WholeAnglesKey,
    _WholeAngleTrimKey,
    _BodiesKey,
    _DownwashKey,
):
    case: int
    title: str
    configuration: str
    axes: Literal["standard", "geometry"]
    reference: _SolvedReference
    counts: dict[str, int]
    state: dict[str, float]
    controls: list[_Deflection]
    designs: list[_Deflection]
    totals: dict[str, float]
    surfaces: list[_SolvedSurface]
    trim: list[_TrimStep]
    warnings: list[str]

# `volar.hinge_moments`'s dict (T2635): `volar hinge --json`'s case object
# (docs/schema/hinge.schema.json).
class _Hinge(TypedDict):
    name: str
    chinge: float
    deflection: float
    moment: Optional[float]

class _HingeMoments(_PolarKeys):
    case: int
    Sref: float
    Cref: float
    density: float
    velocity: float
    hinges: list[_Hinge]

class _MassSensitivities(TypedDict):
    mass: _Complex
    ixx: _Complex
    iyy: _Complex
    izz: _Complex
    ixy: _Complex
    iyz: _Complex
    izx: _Complex

_Level = Literal["one", "two", "three", "worse"]
_LevelWords = Literal["satisfactory", "acceptable", "controllable", "worse than Level 3"]

class _ModeBase(TypedDict):
    re: float
    im: float
    vector: list[_Component]
    name: Literal["short_period", "phugoid", "dutch_roll", "roll", "spiral", "roll_spiral"]
    natural_frequency: float
    damping_ratio: float
    period: Optional[float]
    time_to_half: Optional[float]
    time_to_double: Optional[float]

class _ModeBefore(TypedDict):
    re: float
    im: float
    natural_frequency: float
    damping_ratio: float

class _StateShape(TypedDict):
    state: str
    amplitude: float
    # None for a state that only rounding moves.
    phase: Optional[float]

class _Shape(TypedDict):
    over: Literal["the", "phi"]
    states: list[_StateShape]

class _FormValue(TypedDict):
    re: float
    im: float
    off_by: float

class _ClosedForm(_FormValue, total=False):
    # Only on a phugoid.
    with_lag: _FormValue
    # Only on a Dutch roll.
    with_roll: _FormValue

class _Mode(_ModeBase, total=False):
    # Only with rate_terms=True: the same mode without those terms, None when
    # the system without them has none of this name.
    without_rate_terms: Optional[_ModeBefore]
    # Only on a short period or a Dutch roll of two real roots: the two as one
    # motion.
    pair_frequency: float
    pair_damping_ratio: float
    # Only with conditions=True.
    condition: float
    # Only with levels (cap, n_alpha and pair_level on the short period).
    level: _Level
    level_words: _LevelWords
    requirement: str
    cap: float
    n_alpha: float
    pair_level: _Level
    # And on the Dutch roll.
    roll_sideslip: float
    omega2_phi_beta: float
    damping_frequency_rise: list[float]
    # And on the roll mode.
    time_constant: float | None
    # Only with mass_sensitivities=True.
    mass_sensitivities: _MassSensitivities
    # Only with shapes=True: every state over the pitch or bank angle.
    shape: Optional[_Shape]
    # Only with closed_forms=True: the textbook's formula for the mode.
    closed_form: _ClosedForm

class _ModeState(TypedDict):
    alpha: float
    beta: float
    velocity: float
    mass: float

class _ModeParameters(TypedDict):
    # AVL's root map lists these above its plot, after the trim; bank in degrees.
    CL: float
    CDo: float
    bank: float
    density: float
    turn_radius: float
    xcg: float
    zcg: float

class _ModeMotion(TypedDict):
    # The steady motion the modes are about: bank, elevation and heading in
    # degrees; pb/2V, qc/2V and rb/2V; the CG; and the lengths that scale them.
    attitude: list[float]
    rates: list[float]
    xyz_cg: list[float]
    Cref: float
    Bref: float
    Lunit: float

class _SystemMatrices(TypedDict):
    # x' = a x + b d: rows (and a's columns) in the order of states, b's columns of controls.
    states: list[Literal["u", "w", "q", "the", "v", "p", "r", "phi", "x", "y", "z", "psi"]]
    controls: list[str]
    a: list[list[float]]
    b: list[list[float]]

class _CgMargin(TypedDict):
    offset: float
    offset_cref: float
    xcg: float
    frequency: float
    destabilizing: bool
    mode: Optional[Literal["short_period", "phugoid", "dutch_roll", "roll", "spiral", "roll_spiral"]]

class _DerivativeMargin(TypedDict):
    derivative: str
    value: float
    scale: Optional[float]
    at_value: Optional[float]
    frequency: Optional[float]
    turns: Optional[Literal["unstable", "stable"]]
    mode: Optional[Literal["short_period", "phugoid", "dutch_roll", "roll", "spiral", "roll_spiral"]]
    stop_scale: Optional[float]

# With `trailing_legs=`, `profile_drag=` or `body_velocity=`.
class _ForceOptions(TypedDict):
    trailing_legs: bool
    profile_drag: bool
    body_velocity: bool

class _MatricesKey(TypedDict, total=False):
    # Only with matrices=True.
    matrices: _SystemMatrices
    # Only with cg_margin=True.
    cg_margin: Optional[_CgMargin]
    # Only with margins=.
    margins: list[_DerivativeMargin]
    # Only with designs=.
    designs: dict[str, float]
    # Only with one of the force options switched.
    force_options: _ForceOptions

# The polar keys (`clamped`, ...) are _PolarModesCase's.
# Only for a run case whose density or gravity is zero, as it is without its
# line in the run file.
class _ZeroKey(TypedDict, total=False):
    zero: list[Literal["density", "gravity"]]

# Only for a run case whose Ixx, Iyy and Izz no solid body has: why.
class _OddInertiaKey(TypedDict, total=False):
    odd_inertia: str

class _SameName(TypedDict):
    name: Literal["short_period", "phugoid", "dutch_roll", "roll_spiral"]
    frequencies: list[float]
    off_by: list[float]
    nearest: int
    note: str

# Only for a run case with two oscillations of one name.
class _SameNameKey(TypedDict, total=False):
    same_name: list[_SameName]

# Only with closed_forms=True, for a run case where the formulas are of little
# use: a steep turn, or a short period and a phugoid that are four real roots.
class _ClosedFormLimitsKey(TypedDict, total=False):
    closed_form_limits: list[str]

class _ModesCase(_MatricesKey, _ZeroKey, _OddInertiaKey, _SameNameKey, _ClosedFormLimitsKey):
    case: int
    state: _ModeState
    parameters: _ModeParameters
    motion: _ModeMotion
    eigenvalues: list[_Complex]
    modes: list[_Mode]

# With `polars=` (T2672).
class _PolarModesCase(_ModesCase, _KarmanKeys, _WaveDragKeys):
    clamped: list[_ClampedStrip]
    re_range: Optional[list[float]]
    re_range_at: Optional[_RangeEnds]
    swept: bool

class _SweepColumnCounts(TypedDict, total=False):
    missing: int
    # the level columns only (such as sp_level): rows at levels 1 (satisfactory), 2 (acceptable),
    # 3 (controllable) and 4 (worse than Level 3).
    level_counts: list[int]

class _SweepColumnRange(_SweepColumnCounts):
    name: str
    least: Optional[tuple[float, int]]
    greatest: Optional[tuple[float, int]]

class _SweepSummary(TypedDict):
    solved: int
    failed: int
    failed_rows: list[int]
    columns: list[_SweepColumnRange]

# "class" is a keyword, so this TypedDict takes the functional form.
_SweepLevels = TypedDict(
    "_SweepLevels",
    {"category": Literal["A", "B", "C"], "class": Literal["I", "IIL", "IIC", "III", "IV"]},
)

class _SweepLeftOut(TypedDict):
    line: int
    message: str

class _SweepPointsBase(TypedDict):
    parameters: list[str]
    points: _Floats
    model: Path
    mass: Optional[Path]
    run: Optional[Path]
    geometries: Optional[int]
    design_sets: Optional[int]
    mach_warnings: list[_MachWarning]
    dropped_trims: list[_DroppedTrim]
    uses: _SweepUses

class _SweepPoints(_SweepPointsBase, total=False):
    # Only when [output] has hq_category and hq_class.
    levels: _SweepLevels
    # Only when the sweep has [[derived]] tables.
    derived: _SweepDerived
    # Only when rate_terms finds no wake lag in the model.
    no_wake_lag: _NoWakeLag
    # Only when the base run case leaves out what the model gives.
    left_out: _SweepLeftOut
    # Only when the base run case's center of gravity lies far outside the
    # airplane, or its inertias are no solid body's and the sweep has modes.
    case_notes: list[_SweepLeftOut]
    # Only when surfaces of the model that meet stand in different components.
    split_wings: list[_SplitWing]
    # Only when the model's Sref or Bref belongs to half the wing or to other units.
    reference_doubts: list[_ReferenceDoubt]
    # Only when fast = true changes nothing in the sweep.
    idle_fast: str
    # Only when the sweep has extend_polars = true.
    extended_polars: _ExtendedPolars
    # Only when a stall column's flap has no flap table.
    no_flap_table: _NoFlapTable
    # Only when the section polars can't be right.
    polar_warnings: list[str]

# models: each point's .avl file, by its name in the folder.
class _SweepModels(TypedDict):
    columns: list[str]
    points: _Floats
    models: list[str]

# lag_pairs: [upstream, downstream] surface names for the sweep file's key.
class _NoWakeLag(TypedDict):
    component: int
    surfaces: int
    lag_pairs: list[list[str]]
    message: str

class _SweepDerived(TypedDict):
    paths: list[str]
    points: _Floats

class _DroppedTrim(TypedDict):
    path: str
    message: str

class _CheckErrorBase(TypedDict):
    line: Optional[int]
    message: str

class _CheckError(_CheckErrorBase, total=False):
    # The file that is likely meant, where the one named is missing.
    likely: str

class _MachWarning(TypedDict):
    point: int
    message: str

# What volar.sweep and volar.grid return: their dict, or a DataFrame of it.
class _Columns(Protocol):
    def items(self) -> Iterable[tuple[Any, Any]]: ...

class _FileWarning(TypedDict):
    line: int
    message: str

class _CheckWarning(_FileWarning, total=False):
    # The file that is likely meant, where the one named is missing.
    likely: str

class _FileError(TypedDict):
    line: Optional[int]
    column: Optional[int]
    message: str

# What AVL takes for the control's line and for its value; None where it is
# the control itself. splits_at: ":", "=" or "->" where the name has it, which
# splits its line.
class _MisreadControl(TypedDict):
    control: str
    variable: Optional[str]
    constraint: Optional[str]
    splits_at: Optional[str]

# lines: the line of each section without an airfoil.
class _BareSections(TypedDict):
    surface: str
    lines: list[int]

# camber: a fraction of the chord; angle: degrees.
class _TurnedSection(TypedDict):
    line: int
    camber: float
    angle: float

class _TurnedFin(TypedDict):
    surface: str
    sections: list[_TurnedSection]

# y: the least and the largest of its sections.
class _LoneHalf(TypedDict):
    surface: str
    side: Literal["right", "left"]
    y: list[float]

class _ReferenceDoubt(TypedDict):
    values: list[Literal["Sref", "Bref", "Xref", "Yref", "Zref"]]
    message: str

# core: the numbers of the CORE line that keeps the two apart.
class _WakeCore(TypedDict):
    upstream: str
    downstream: str
    height: float
    radius: float
    strip_width: Optional[float]
    core: list[float]

class _NoWakeLagPairs(TypedDict):
    component: int
    surfaces: int
    lag_pairs: list[list[str]]

# parameters: the .avl file's values of what the case leaves out, by name.
class _LeftOut(TypedDict):
    line: int
    case: int
    message: str
    parameters: dict[str, Optional[float]]

class _CheckRunBase(TypedDict):
    file: str
    cases: int
    warnings: list[_CheckWarning]
    left_out: list[_LeftOut]

# parameters: the names of what the case lacks.
class _NotForModes(TypedDict):
    line: int
    case: int
    message: str
    parameters: list[str]

# parameters: the run case's values that differ, mass_file: that file's.
class _OtherMass(TypedDict):
    line: int
    case: int
    message: str
    parameters: dict[str, float]
    mass_file: dict[str, float]

class _OddInertia(TypedDict):
    line: int
    case: int
    message: str

class _FarCase(TypedDict):
    line: int
    case: int
    message: str

class _CheckRun(_CheckRunBase, total=False):
    # Only when AVL reads no run case from the file.
    error: _CheckWarning
    # Only when a case with a mass or an inertia lacks another value that
    # volar modes needs.
    not_for_modes: list[_NotForModes]
    # Only when a case's center of gravity lies far outside the airplane.
    far_centers: list[_FarCase]
    # Only when no solid body has a case's Ixx, Iyy and Izz.
    odd_inertias: list[_OddInertia]
    # Only when no run case has the .mass file's mass and inertias.
    other_mass: _OtherMass

# Surfaces that meet, such as a wing's panels, in different components.
class _SplitWing(TypedDict):
    surfaces: list[str]
    components: list[int]
    component: int

# Surfaces that meet with strips of very different width, the narrow ones first.
class _UnevenJointBase(TypedDict):
    surfaces: list[str]
    widths: list[float]

class _UnevenJoint(_UnevenJointBase, total=False):
    strips: int

class _CheckBase(TypedDict):
    file: str
    status: Literal["loaded", "error"]

class _Check(_CheckBase, total=False):
    # Only for a refused file.
    error: _FileError
    # For every file that loads.
    latin1: bool
    warnings: list[_CheckWarning]
    surfaces: int
    bodies: int
    summary: dict[str, Optional[float]]
    # Only when they apply.
    mass: dict[str, object]
    run: _CheckRun
    polars: dict[str, object]
    empty_surfaces: list[str]
    idle_controls: list[str]
    bare_sections: list[_BareSections]
    turned_fins: list[_TurnedFin]
    lone_halves: list[_LoneHalf]
    reference_doubts: list[_ReferenceDoubt]
    misread_controls: list[_MisreadControl]
    slopes_off: list[Literal["CDffd", "ed", "CDffg", "eg"]]
    no_wake_lag: _NoWakeLagPairs
    wake_cores: list[_WakeCore]
    split_wings: list[_SplitWing]
    uneven_joints: list[_UnevenJoint]

class _MassQuantity(TypedDict):
    name: str
    name_bytes: list[int]
    value: Optional[float]

class _MassUnits(TypedDict):
    length: _MassQuantity
    mass: _MassQuantity
    time: _MassQuantity
    gravity: _MassQuantity
    density: _MassQuantity

class _MassDerivedUnits(TypedDict):
    acceleration: _MassQuantity
    area: _MassQuantity
    density: _MassQuantity
    force: _MassQuantity
    inertia: _MassQuantity
    velocity: _MassQuantity

class _MassInertia(TypedDict):
    ixx: Optional[float]
    iyy: Optional[float]
    izz: Optional[float]
    ixy: Optional[float]
    ixz: Optional[float]
    iyz: Optional[float]

class _ApparentMasses(TypedDict):
    mxx: Optional[float]
    myy: Optional[float]
    mzz: Optional[float]
    mxy: Optional[float]
    mxz: Optional[float]
    myz: Optional[float]

class _ApparentSurface(TypedDict):
    name: str
    mass: _ApparentMasses
    inertia: _MassInertia

class _Apparent(TypedDict):
    mass: _ApparentMasses
    inertia: _MassInertia
    surfaces: list[_ApparentSurface]

class _MassBase(TypedDict):
    file: str
    status: Literal["loaded"]
    avl: Optional[str]
    mass: Optional[float]
    # None each when the masses add up to zero.
    cg: list[Optional[float]]
    inertia: _MassInertia
    reference_point: list[Optional[float]]
    units: _MassUnits
    derived_units: _MassDerivedUnits
    latin1: bool
    warnings: list[_FileWarning]

class _NotSet(TypedDict):
    name: Literal["g", "rho"]
    message: str

class _Mass(_MassBase, total=False):
    # Only for a file that names its units and leaves one of them out.
    not_set: list[_NotSet]
    # Only for a file with a row whose Ixx, Iyy and Izz no solid body has.
    odd_inertias: list[_FileWarning]
    # Only with apparent=True.
    apparent: _Apparent

class _CheckSweepBase(TypedDict):
    file: str
    status: Literal["ok", "error"]
    points: Optional[int]
    error: Optional[_CheckError]
    # `error` and then every other refused table.
    errors: list[_CheckError]
    mach_warnings: list[_MachWarning]
    dropped_trims: list[_DroppedTrim]

class _SweepPolars(TypedDict):
    file: str
    path: str
    karman_tsien: bool
    wave_drag: Optional[float]
    # T3674: the polars that end past stall carried on, for the stall columns.
    extend_polars: bool

class _SweepModeSystem(TypedDict):
    approximate: bool
    rate_terms: bool
    lag: Optional[str]
    lag_pairs: list[list[str]]

class _SweepUses(TypedDict):
    model: str
    mass: Optional[str]
    run: Optional[str]
    case: int
    # Every point is a pull-up at this many times the weight.
    load_factor: Optional[float]
    polars: Optional[_SweepPolars]
    mode_system: _SweepModeSystem

class _CheckSweep(_CheckSweepBase, total=False):
    # Only for a sweep that passes.
    uses: _SweepUses
    # Only when a sweep that passes has hq_category and hq_class.
    levels: _SweepLevels
    # Only when a passing sweep's rate_terms finds no wake lag in the model.
    no_wake_lag: _NoWakeLag
    # Only when a passing sweep's base run case leaves out what the model gives.
    left_out: _SweepLeftOut
    # Only when a passing sweep's base run case's center of gravity lies far outside
    # the airplane, or its inertias are no solid body's and the sweep has modes.
    case_notes: list[_SweepLeftOut]
    # Only when surfaces of a passing sweep's model that meet stand in different components.
    split_wings: list[_SplitWing]
    # Only when the Sref or Bref of a passing sweep's model belongs to half the wing or to other units.
    reference_doubts: list[_ReferenceDoubt]
    # Only when fast = true changes nothing in a passing sweep.
    idle_fast: str
    # Only when a passing sweep has extend_polars = true.
    extended_polars: _ExtendedPolars
    # Only when a passing sweep's stall column has a flap without a flap table.
    no_flap_table: _NoFlapTable
    # Only when a passing sweep's section polars can't be right.
    polar_warnings: list[str]

class _DoubledSensitivity(TypedDict):
    step: float
    derivatives: Optional[dict[str, Optional[float]]]
    bounds: Optional[dict[str, Optional[float]]]
    relative_error: Optional[float]
    error: Optional[str]

class _DoubledKey(TypedDict, total=False):
    # Only with doubled=True.
    doubled: _DoubledSensitivity

class _PathSensitivity(_DoubledKey):
    path: str
    value: float
    step: float
    derivatives: Optional[dict[str, Optional[float]]]
    bounds: Optional[dict[str, Optional[float]]]
    relative_error: Optional[float]
    error: Optional[str]

class _MeshDecides(TypedDict):
    numbers: int
    signs: int
    apart: int

class _MeshDecidesKey(TypedDict, total=False):
    # Only with doubled=True and a path solved at both counts.
    mesh_decides: _MeshDecides

class _Sensitivities(_MeshDecidesKey):
    case: int
    columns: list[str]
    fast: bool
    paths: list[_PathSensitivity]

class _BestRow(TypedDict):
    row: int
    parameters: dict[str, float]
    outputs: dict[str, Optional[float]]

class _Top(TypedDict):
    parameter: str
    at: float
    value: Optional[float]
    beside: Optional[list[int]]
    why: Optional[str]

# `between` with `between=True` only.
class _BestRowBetween(_BestRow, total=False):
    between: _Top

class _SweepBest(TypedDict):
    column: str
    greatest: bool
    per: Optional[str]
    rows: list[_BestRowBetween]

class _Unreached(TypedDict):
    at: Optional[float]
    least: Optional[float]
    greatest: Optional[float]

class _Between(TypedDict):
    parameter: str
    at: Optional[float]
    before: Optional[int]

# `between` with `between=True` only.
class _FirstRow(_BestRow, total=False):
    between: _Between

class _SweepFirst(TypedDict):
    column: str
    value: float
    per: Optional[str]
    rows: list[_FirstRow]
    unreached: list[_Unreached]

# `volar.strip_polars`'s columns (T2617), one entry per strip and alpha.
class _StripPolarsMcr(TypedDict, total=False):
    # With `critical_mach=True` (T2706), and `wave_drag=KAPPA` too (T2707).
    mcr: _Floats
    cdw: _Floats

class _StripPolars(_StripPolarsMcr):
    strip: npt.NDArray[np.int64]
    re: _Floats
    mach: _Floats
    alpha: _Floats
    cl: _Floats
    cd: _Floats
    cm: _Floats
    table_cd: _Floats
    table_cm: _Floats

# `volar.shear`'s dict (T2636): `volar shear --json`'s case object
# (docs/schema/shear.schema.json), the stations as columns.
class _Stations(TypedDict):
    y: _Floats
    shear: _Floats
    moment: _Floats

class _ShearSurface(TypedDict):
    name: str
    image_of: Optional[int]
    y_min: float
    y_max: float
    stations: _Stations

# Where a surface goes on from the tip of another (T3963).
class _ShearJoint(TypedDict):
    inner: str
    outer: str
    y: float
    shear: float
    moment: float
    root_shear: float
    root_moment: float

class _ShearKeys(_PolarKeys, total=False):
    joints: list[_ShearJoint]

class _Shear(_ShearKeys):
    case: int
    title: str
    Mach: float
    alpha: float
    beta: float
    CL: float
    Sref: float
    Bref: float
    surfaces: list[_ShearSurface]

# With `torsion=True` (T2668).
class _TorsionStations(_Stations):
    torsion: _Floats

class _TorsionSurface(TypedDict):
    name: str
    image_of: Optional[int]
    y_min: float
    y_max: float
    stations: _TorsionStations

class _ShearTorsion(_ShearKeys):
    case: int
    title: str
    Mach: float
    alpha: float
    beta: float
    CL: float
    Sref: float
    Bref: float
    surfaces: list[_TorsionSurface]

# The solved state in `volar.survey`'s and `volar.pressures`' dicts, degrees.
class _SolvedState(TypedDict):
    alpha: float
    beta: float
    Mach: float

# `volar.survey`'s arrays (T2804), of the points' shape.
class _Survey(TypedDict):
    case: int
    state: _SolvedState
    velocity: _Floats
    speed: _Floats
    mach: _Floats
    alpha_deg: _Floats
    beta_deg: _Floats
    cp0: _Floats

# `volar.pressures`' columns (T2804), one entry per vortex element.
class _Pressures(TypedDict):
    case: int
    state: _SolvedState
    surfaces: list[str]
    surface: npt.NDArray[np.int64]
    strip: npt.NDArray[np.int64]
    vortex: npt.NDArray[np.int64]
    point_lower: _Floats
    point_upper: _Floats
    cp_lower: _Floats
    cp_upper: _Floats

# `volar.loads`'s columns (T2638), one entry per load.
class _Loads(TypedDict):
    case: int
    q: float
    kind: npt.NDArray[np.str_]
    surface_or_body: npt.NDArray[np.int64]
    strip_or_segment: npt.NDArray[np.int64]
    vortex: npt.NDArray[np.int64]
    point: _Floats
    force: _Floats

# With `polars=` (T2641).
class _PolarLoads(_Loads, _KarmanKeys, _WaveDragKeys):
    clamped: list[_ClampedStrip]
    re_range: Optional[list[float]]
    re_range_at: Optional[_RangeEnds]
    swept: bool

# With `per_strip=True` (T2665): one entry per strip or body segment.
class _StripLoads(TypedDict):
    case: int
    q: float
    kind: npt.NDArray[np.str_]
    surface_or_body: npt.NDArray[np.int64]
    strip_or_segment: npt.NDArray[np.int64]
    point: _Floats
    force: _Floats
    moment: _Floats

class _PolarStripLoads(_StripLoads, _KarmanKeys, _WaveDragKeys):
    clamped: list[_ClampedStrip]
    re_range: Optional[list[float]]
    re_range_at: Optional[_RangeEnds]
    swept: bool

class _Arrays(TypedDict):
    le: _Floats
    chord: _Floats
    area: _Floats
    c_cl: _Floats
    ai: _Floats
    cl_norm: _Floats
    cl: _Floats
    cd: _Floats
    cdv: _Floats
    cm_c4: _Floats
    cm_LE: _Floats
    xcp: _Floats
    surface: npt.NDArray[np.int64]
    dcp: _Floats
    gamma: _Floats
    vortex_point: _Floats
    vortex_force: _Floats
    outputs: dict[str, float]

class _PolarArrays(_Arrays, _PolarState): ...

class _ClMax(TypedDict):
    CL: float
    alpha: float

class _StallOnset(TypedDict):
    alpha: float
    below: Optional[float]
    strip: int
    message: Optional[str]

# With extend_polars=True: the strips past their own polar's end.
class _MadeUpStrips(TypedDict, total=False):
    made_up: npt.NDArray[np.bool_]

class _MadeUpCount(TypedDict, total=False):
    made_up: _Floats
    stalled_down: _Floats

# With refine=True: the largest lift in steps of 0.05 degrees; `trim` with
# cm_zero.
_RefinedAt = TypedDict(
    "_RefinedAt",
    {"of": Literal["CLmax", "first_peak", "CLmin"], "CL": float, "alpha": float, "from": float, "to": float},
)

class _RefinedLift(_RefinedAt, total=False):
    trim: float
    from_stalled: Literal[True]

class _Refined(TypedDict, total=False):
    refined: Optional[_RefinedLift]
    refined_least: Optional[_RefinedLift]

# With induced_drag=True: the largest CL / (CDvis + CDind) of the angles.
_BestGlideAt = TypedDict(
    "_BestGlideAt",
    {"CL/CD": float, "alpha": float, "at_end": Optional[Literal["least", "largest", "only"]]},
)
_FineGlideAt = TypedDict("_FineGlideAt", {"CL/CD": float, "alpha": float, "from": float, "to": float})

class _FineGlide(_FineGlideAt, total=False):
    # Of a run case or a mass file with a mass, a gravity and a density.
    speed: float
    sink: float
    trim: float
    from_stalled: Literal[True]

# With refine=True, and at no end of the angles.
class _BestGlide(_BestGlideAt, total=False):
    # Where the next angle on that side has no solution.
    no_solution: Literal["below", "above", "both"]
    speed: float
    sink: float
    refined: _FineGlide
    other_drag: float
    # Without other_drag: the run case's CDo, where it is not zero.
    left_out_CDo: float

# Of a run case or a mass file with a mass, a gravity and a density, where an
# angle lifts: the glide that loses height the most slowly.
_LeastSinkAt = TypedDict(
    "_LeastSinkAt",
    {
        "sink": float,
        "speed": float,
        "alpha": float,
        "CL/CD": float,
        "at_end": Optional[Literal["least", "largest", "only"]],
    },
)

# With refine=True, and at no end of the angles.
class _LeastSink(_LeastSinkAt, total=False):
    no_solution: Literal["below", "above", "both"]
    refined: _FineGlide

class _Glide(TypedDict, total=False):
    best_glide: Optional[_BestGlide]
    least_sink: _LeastSink

# With own_speed=True: the speed at whose Reynolds numbers each angle's polars
# are read.
class _OwnSpeed(TypedDict, total=False):
    own_speed: _Floats

# With at_cl=: the angle that carries this lift, or None and why in `message`;
# `CDind` with induced_drag, `trim` with cm_zero. A list for a list of lifts.
class _AtLiftAlways(TypedDict):
    CL: float
    alpha: Optional[float]
    message: Optional[str]

class _AtLift(_AtLiftAlways, total=False):
    CDvis: float
    Cm: float
    stalled: int
    CDind: float
    trim: float

class _AtCl(TypedDict, total=False):
    at_CL: Union[_AtLift, list[_AtLift]]

class _Stall(_KarmanKeys, _MadeUpStrips, _Refined, _Glide, _OwnSpeed, _AtCl):
    alpha: _Floats
    CL: _Floats
    CL_lattice: _Floats
    CDvis: _Floats
    Cm: _Floats
    on_branch: npt.NDArray[np.bool_]
    # The angle (radians) of the state each was solved from; NaN from the strips
    # as drawn and without a solution.
    from_alpha: _Floats
    cl: _Floats
    cd: _Floats
    decambering: _Floats
    alpha_eff: _Floats
    stalled: npt.NDArray[np.bool_]
    stalled_down: npt.NDArray[np.bool_]
    alpha_stall: _Floats
    message: list[Optional[str]]
    warning: list[Optional[str]]
    CLmax: Optional[_ClMax]
    first_peak: Optional[_ClMax]
    CLmin: Optional[_ClMax]
    CLmax_at_end: Optional[Literal["least", "largest", "only"]]
    onset: Optional[_StallOnset]
    onset_down: Optional[_StallOnset]

# With at_speed=: the same at the lift of level flight at this speed.
class _AtSpeedLift(_AtLift):
    speed: float

class _AtSpeed(TypedDict, total=False):
    at_speed: Union[_AtSpeedLift, list[_AtSpeedLift]]

# `volar.stall_polar`'s columns, one entry per angle.
class _StallPolar(_MadeUpCount, _Refined, _OwnSpeed, _AtCl, _AtSpeed):
    alpha: _Floats
    CL: _Floats
    CL_lattice: _Floats
    CDvis: _Floats
    Cm: _Floats
    stalled: _Floats
    on_branch: npt.NDArray[np.bool_]
    message: list[Optional[str]]

class Model:
    """A configuration loaded by `volar.load`."""

    @property
    def title(self) -> str: ...
    @property
    def controls(self) -> list[str]: ...
    @property
    def designs(self) -> list[str]: ...
    @property
    def n_cases(self) -> int: ...
    def prepare(
        self,
        case: int = 1,
        *,
        mach: Optional[float] = None,
        xyz_ref: Optional[Sequence[float]] = None,
        cdref: Optional[float] = None,
        designs: Optional[Mapping[str, float]] = None,
        trailing_legs: bool = False,
        profile_drag: bool = True,
        body_velocity: bool = False,
    ) -> Prepared: ...

class Prepared:
    """A setup about one Mach number and reference point, made by `Model.prepare`."""

    @property
    def mach(self) -> float: ...
    @property
    def xyz_ref(self) -> list[float]: ...
    @property
    def cdref(self) -> float: ...
    @overload
    def evaluate(
        self,
        alpha: float = 0.0,
        beta: float = 0.0,
        wrot: Sequence[float] = ...,
        delcon: Optional[Sequence[float]] = None,
        *,
        designs: Optional[Mapping[str, float]] = None,
        fast: bool = False,
        polars: None = None,
    ) -> dict[str, float]: ...
    @overload
    def evaluate(
        self,
        alpha: float = 0.0,
        beta: float = 0.0,
        wrot: Sequence[float] = ...,
        delcon: Optional[Sequence[float]] = None,
        *,
        designs: Optional[Mapping[str, float]] = None,
        polars: _Path,
        karman_tsien: bool = False,
        kappa: Optional[float] = None,
        wave_drag: Optional[float] = None,
    ) -> _PolarOutputs: ...
    @overload
    def evaluate_arrays(
        self,
        alpha: float = 0.0,
        beta: float = 0.0,
        wrot: Sequence[float] = ...,
        delcon: Optional[Sequence[float]] = None,
        *,
        designs: Optional[Mapping[str, float]] = None,
        fast: bool = False,
        polars: None = None,
    ) -> _Arrays: ...
    @overload
    def evaluate_arrays(
        self,
        alpha: float = 0.0,
        beta: float = 0.0,
        wrot: Sequence[float] = ...,
        delcon: Optional[Sequence[float]] = None,
        *,
        designs: Optional[Mapping[str, float]] = None,
        polars: _Path,
        karman_tsien: bool = False,
        kappa: Optional[float] = None,
        wave_drag: Optional[float] = None,
    ) -> _PolarArrays: ...
    @overload
    def derivatives(
        self,
        alpha: float = 0.0,
        beta: float = 0.0,
        wrot: Sequence[float] = ...,
        delcon: Optional[Sequence[float]] = None,
        *,
        designs: Optional[Mapping[str, float]] = None,
        axes: Literal["stability", "mixed"] = "stability",
        fast: bool = False,
        polars: Optional[_Path] = None,
        karman_tsien: bool = False,
        kappa: Optional[float] = None,
        wave_drag: Optional[float] = None,
    ) -> _StabilityDerivatives: ...
    @overload
    def derivatives(
        self,
        alpha: float = 0.0,
        beta: float = 0.0,
        wrot: Sequence[float] = ...,
        delcon: Optional[Sequence[float]] = None,
        *,
        designs: Optional[Mapping[str, float]] = None,
        axes: Literal["body"],
        fast: bool = False,
        polars: Optional[_Path] = None,
        karman_tsien: bool = False,
        kappa: Optional[float] = None,
        wave_drag: Optional[float] = None,
    ) -> _BodyDerivatives: ...
    @overload
    def evaluate_batch(
        self, states: _States, *, fast: bool = False, polars: None = None
    ) -> list[dict[str, float]]: ...
    @overload
    def evaluate_batch(
        self,
        states: _States,
        *,
        polars: _Path,
        karman_tsien: bool = False,
        kappa: Optional[float] = None,
        wave_drag: Optional[float] = None,
    ) -> list[_PolarOutputs]: ...
    @overload
    def evaluate_batch(
        self,
        states: _States,
        *,
        fast: bool = False,
        polars: Optional[_Path] = None,
        karman_tsien: bool = False,
        kappa: Optional[float] = None,
        wave_drag: Optional[float] = None,
        columns: Sequence[str],
    ) -> dict[str, _Floats]: ...
    @overload
    def derivatives_batch(
        self,
        states: _States,
        *,
        axes: Literal["stability", "mixed"] = "stability",
        fast: bool = False,
        polars: Optional[_Path] = None,
        karman_tsien: bool = False,
        kappa: Optional[float] = None,
        wave_drag: Optional[float] = None,
    ) -> list[_StabilityDerivatives]: ...
    @overload
    def derivatives_batch(
        self,
        states: _States,
        *,
        axes: Literal["body"],
        fast: bool = False,
        polars: Optional[_Path] = None,
        karman_tsien: bool = False,
        kappa: Optional[float] = None,
        wave_drag: Optional[float] = None,
    ) -> list[_BodyDerivatives]: ...
    @overload
    def derivatives_batch(
        self,
        states: _States,
        *,
        axes: Literal["stability", "mixed", "body"] = "stability",
        fast: bool = False,
        polars: Optional[_Path] = None,
        karman_tsien: bool = False,
        kappa: Optional[float] = None,
        wave_drag: Optional[float] = None,
        columns: Sequence[str],
    ) -> dict[str, _Floats]: ...
    @overload
    def stall(
        self,
        alpha: Union[float, Sequence[float], _Floats],
        beta: float = 0.0,
        wrot: Sequence[float] = ...,
        delcon: Optional[Sequence[float]] = None,
        *,
        polars: _Path,
        karman_tsien: bool = False,
        kappa: Optional[float] = None,
        induced_drag: Literal[False] = False,
        other_drag: None = None,
        speed_polar: Literal[False] = False,
        own_speed: bool = False,
        damping: Literal[False] = False,
        autorotation: Literal[False] = False,
        cm_zero: None = None,
        extend_polars: bool = False,
        refine: bool = False,
        deflections: None = None,
        at_cl: Union[float, Sequence[float], None] = None,
        xyz_ref: None = None,
    ) -> _Stall: ...
    @overload
    def stall(
        self,
        alpha: Union[float, Sequence[float], _Floats],
        beta: float = 0.0,
        wrot: Sequence[float] = ...,
        delcon: Optional[Sequence[float]] = None,
        *,
        polars: _Path,
        karman_tsien: bool = False,
        kappa: Optional[float] = None,
        induced_drag: bool = False,
        other_drag: Optional[float] = None,
        speed_polar: bool = False,
        own_speed: bool = False,
        damping: bool,
        autorotation: _Rolls = False,
        cm_zero: Optional[_Held] = None,
        extend_polars: bool = False,
        refine: bool = False,
        deflections: None = None,
        at_cl: Union[float, Sequence[float], None] = None,
        xyz_ref: None = None,
    ) -> dict[str, Any]: ...
    @overload
    def stall(
        self,
        alpha: Union[float, Sequence[float], _Floats],
        beta: float = 0.0,
        wrot: Sequence[float] = ...,
        delcon: Optional[Sequence[float]] = None,
        *,
        polars: _Path,
        karman_tsien: bool = False,
        kappa: Optional[float] = None,
        induced_drag: bool,
        other_drag: Optional[float] = None,
        speed_polar: bool = False,
        own_speed: bool = False,
        damping: bool = False,
        autorotation: _Rolls = False,
        cm_zero: Optional[_Held] = None,
        extend_polars: bool = False,
        refine: bool = False,
        deflections: None = None,
        at_cl: Union[float, Sequence[float], None] = None,
        xyz_ref: None = None,
    ) -> dict[str, Any]: ...
    @overload
    def stall(
        self,
        alpha: Union[float, Sequence[float], _Floats],
        beta: float = 0.0,
        wrot: Sequence[float] = ...,
        delcon: Optional[Sequence[float]] = None,
        *,
        polars: _Path,
        karman_tsien: bool = False,
        kappa: Optional[float] = None,
        induced_drag: bool = False,
        other_drag: Optional[float] = None,
        speed_polar: bool = False,
        own_speed: bool = False,
        damping: bool = False,
        autorotation: _Rolls,
        cm_zero: Optional[_Held] = None,
        extend_polars: bool = False,
        refine: bool = False,
        deflections: None = None,
        at_cl: Union[float, Sequence[float], None] = None,
        xyz_ref: None = None,
    ) -> dict[str, Any]: ...
    @overload
    def stall(
        self,
        alpha: Union[float, Sequence[float], _Floats],
        beta: float = 0.0,
        wrot: Sequence[float] = ...,
        delcon: Optional[Sequence[float]] = None,
        *,
        polars: _Path,
        karman_tsien: bool = False,
        kappa: Optional[float] = None,
        induced_drag: bool = False,
        other_drag: Optional[float] = None,
        speed_polar: bool = False,
        own_speed: bool = False,
        damping: bool = False,
        autorotation: _Rolls = False,
        cm_zero: _Held,
        extend_polars: bool = False,
        refine: bool = False,
        deflections: None = None,
        at_cl: Union[float, Sequence[float], None] = None,
        xyz_ref: None = None,
    ) -> dict[str, Any]: ...
    # Each deflection of one control: a dict for each.
    @overload
    def stall(
        self,
        alpha: Union[float, Sequence[float], _Floats],
        beta: float = 0.0,
        wrot: Sequence[float] = ...,
        delcon: Optional[Sequence[float]] = None,
        *,
        polars: _Path,
        karman_tsien: bool = False,
        kappa: Optional[float] = None,
        induced_drag: bool = False,
        other_drag: Optional[float] = None,
        speed_polar: bool = False,
        own_speed: bool = False,
        damping: bool = False,
        autorotation: _Rolls = False,
        cm_zero: Optional[_Held] = None,
        extend_polars: bool = False,
        refine: bool = False,
        deflections: Mapping[str, Union[float, Sequence[float], _Floats]],
        at_cl: Union[float, Sequence[float], None] = None,
        xyz_ref: None = None,
    ) -> list[dict[str, Any]]: ...
    # Each place of the center of gravity: a dict for each.
    @overload
    def stall(
        self,
        alpha: Union[float, Sequence[float], _Floats],
        beta: float = 0.0,
        wrot: Sequence[float] = ...,
        delcon: Optional[Sequence[float]] = None,
        *,
        polars: _Path,
        karman_tsien: bool = False,
        kappa: Optional[float] = None,
        induced_drag: bool = False,
        other_drag: Optional[float] = None,
        speed_polar: bool = False,
        own_speed: bool = False,
        damping: bool = False,
        autorotation: _Rolls = False,
        cm_zero: Optional[_Held] = None,
        extend_polars: bool = False,
        refine: bool = False,
        deflections: None = None,
        at_cl: Union[float, Sequence[float], None] = None,
        xyz_ref: Union[Sequence[Sequence[float]], _Floats],
    ) -> list[dict[str, Any]]: ...
    @overload
    def trim(
        self,
        case: Optional[int] = None,
        *,
        cl: Optional[float] = None,
        alpha: Optional[float] = None,
        polars: None = None,
    ) -> _Trimmed: ...
    @overload
    def trim(
        self,
        case: Optional[int] = None,
        *,
        cl: Optional[float] = None,
        alpha: Optional[float] = None,
        polars: _Path,
        karman_tsien: bool = False,
        kappa: Optional[float] = None,
        wave_drag: Optional[float] = None,
    ) -> _PolarTrimmed: ...

def load(path: _Path) -> Model: ...
def sweep_csv(
    path: _Path,
    *,
    fast: Optional[bool] = None,
    points: Optional[Sequence[Sequence[float]]] = None,
    progress: Optional[_Progress] = None,
) -> str: ...
def rerun_failed(
    path: _Path, csv: _Path, *, fast: Optional[bool] = None, progress: Optional[_Progress] = None
) -> str: ...
def failed_parameters(path: _Path, csv: Optional[_Path] = None) -> str: ...
@overload
def sweep(
    path: _Path, *, fast: Optional[bool] = None, summary: Literal[False] = False, progress: Optional[_Progress] = None
) -> dict[str, object]: ...
@overload
def sweep(
    path: _Path, *, fast: Optional[bool] = None, summary: Literal[True], progress: Optional[_Progress] = None
) -> tuple[dict[str, object], _SweepSummary]: ...
def sweep_points(path: _Path) -> _SweepPoints: ...
def track_modes(answers: Sequence[_ModesCase]) -> list[list[int]]: ...
def sweep_models(path: _Path, folder: _Path, *, force: bool = False) -> _SweepModels: ...
def check(path: _Path, *, polars: Optional[_Path] = None) -> _Check: ...
def check_sweep(path: _Path) -> _CheckSweep: ...
def mass(path: _Path, *, avl: Optional[_Path] = None, apparent: bool = False) -> _Mass: ...
@overload
def derivatives(
    path: _Path,
    case: int = 1,
    *,
    axes: Literal["stability", "mixed"] = "stability",
    by_surface: bool = False,
    per_g: Union[bool, float] = False,
    wake_cores: bool = False,
    trefftz_slopes: bool = False,
    alpha: Optional[float] = None,
    beta: Optional[float] = None,
    mach: Optional[float] = None,
    controls: Optional[dict[str, float]] = None,
    cl: Optional[float] = None,
    velocity: Optional[float] = None,
    load_factor: Optional[float] = None,
    cm_zero: Union[str, Sequence[str], None] = None,
    roll_zero: Union[str, Sequence[str], None] = None,
    yaw_zero: Union[str, Sequence[str], None] = None,
    cg: Optional[float] = None,
    static_margin: Optional[float] = None,
    designs: Optional[dict[str, float]] = None,
    polars: Optional[_Path] = None,
    karman_tsien: bool = False,
    kappa: Optional[float] = None,
    wave_drag: Optional[float] = None,
    trailing_legs: bool = False,
    profile_drag: bool = True,
    body_velocity: bool = False,
) -> _StabilityDerivatives: ...
@overload
def derivatives(
    path: _Path,
    case: int = 1,
    *,
    axes: Literal["body"],
    by_surface: Literal[False] = False,
    per_g: Literal[False] = False,
    wake_cores: Literal[False] = False,
    trefftz_slopes: Literal[False] = False,
    alpha: Optional[float] = None,
    beta: Optional[float] = None,
    mach: Optional[float] = None,
    controls: Optional[dict[str, float]] = None,
    cl: Optional[float] = None,
    velocity: Optional[float] = None,
    load_factor: Optional[float] = None,
    cm_zero: Union[str, Sequence[str], None] = None,
    roll_zero: Union[str, Sequence[str], None] = None,
    yaw_zero: Union[str, Sequence[str], None] = None,
    cg: Optional[float] = None,
    static_margin: Optional[float] = None,
    designs: Optional[dict[str, float]] = None,
    polars: Optional[_Path] = None,
    karman_tsien: bool = False,
    kappa: Optional[float] = None,
    wave_drag: Optional[float] = None,
    trailing_legs: bool = False,
    profile_drag: bool = True,
    body_velocity: bool = False,
) -> _BodyDerivatives: ...
@overload
def derivatives(
    path: _Path,
    case: Optional[Sequence[int]],
    *,
    axes: Literal["stability", "mixed"] = "stability",
    by_surface: bool = False,
    per_g: Union[bool, float] = False,
    wake_cores: bool = False,
    trefftz_slopes: bool = False,
    alpha: Optional[float] = None,
    beta: Optional[float] = None,
    mach: Optional[float] = None,
    controls: Optional[dict[str, float]] = None,
    cl: Optional[float] = None,
    velocity: Optional[float] = None,
    load_factor: Optional[float] = None,
    cm_zero: Union[str, Sequence[str], None] = None,
    roll_zero: Union[str, Sequence[str], None] = None,
    yaw_zero: Union[str, Sequence[str], None] = None,
    cg: Optional[float] = None,
    static_margin: Optional[float] = None,
    designs: Optional[dict[str, float]] = None,
    polars: Optional[_Path] = None,
    karman_tsien: bool = False,
    kappa: Optional[float] = None,
    wave_drag: Optional[float] = None,
    trailing_legs: bool = False,
    profile_drag: bool = True,
    body_velocity: bool = False,
    skip: bool = False,
) -> list[_StabilityDerivatives]: ...
@overload
def derivatives(
    path: _Path,
    case: Optional[Sequence[int]],
    *,
    axes: Literal["body"],
    by_surface: Literal[False] = False,
    per_g: Literal[False] = False,
    wake_cores: Literal[False] = False,
    trefftz_slopes: Literal[False] = False,
    alpha: Optional[float] = None,
    beta: Optional[float] = None,
    mach: Optional[float] = None,
    controls: Optional[dict[str, float]] = None,
    cl: Optional[float] = None,
    velocity: Optional[float] = None,
    load_factor: Optional[float] = None,
    cm_zero: Union[str, Sequence[str], None] = None,
    roll_zero: Union[str, Sequence[str], None] = None,
    yaw_zero: Union[str, Sequence[str], None] = None,
    cg: Optional[float] = None,
    static_margin: Optional[float] = None,
    designs: Optional[dict[str, float]] = None,
    polars: Optional[_Path] = None,
    karman_tsien: bool = False,
    kappa: Optional[float] = None,
    wave_drag: Optional[float] = None,
    trailing_legs: bool = False,
    profile_drag: bool = True,
    body_velocity: bool = False,
    skip: bool = False,
) -> list[_BodyDerivatives]: ...
@overload
def solve(
    path: _Path,
    case: int = 1,
    *,
    elements: Union[bool, str] = False,
    alpha: Optional[float] = None,
    beta: Optional[float] = None,
    mach: Optional[float] = None,
    controls: Optional[dict[str, float]] = None,
    cl: Optional[float] = None,
    velocity: Optional[float] = None,
    load_factor: Optional[float] = None,
    cm_zero: Union[str, Sequence[str], None] = None,
    roll_zero: Union[str, Sequence[str], None] = None,
    yaw_zero: Union[str, Sequence[str], None] = None,
    cg: Optional[float] = None,
    static_margin: Optional[float] = None,
    designs: Optional[dict[str, float]] = None,
    polars: Optional[_Path] = None,
    karman_tsien: bool = False,
    critical_mach: bool = False,
    kappa: Optional[float] = None,
    wave_drag: Optional[float] = None,
    decamber: bool = False,
    extend_polars: bool = False,
    convergence: bool = False,
    trim_convergence: bool = False,
    whole_angles: bool = False,
    whole_angle_trim: bool = False,
    trailing_legs: bool = False,
    profile_drag: bool = True,
    body_velocity: bool = False,
) -> _Solved: ...
@overload
def solve(
    path: _Path,
    case: Optional[Sequence[int]],
    *,
    elements: Union[bool, str] = False,
    alpha: Optional[float] = None,
    beta: Optional[float] = None,
    mach: Optional[float] = None,
    controls: Optional[dict[str, float]] = None,
    cl: Optional[float] = None,
    velocity: Optional[float] = None,
    load_factor: Optional[float] = None,
    cm_zero: Union[str, Sequence[str], None] = None,
    roll_zero: Union[str, Sequence[str], None] = None,
    yaw_zero: Union[str, Sequence[str], None] = None,
    cg: Optional[float] = None,
    static_margin: Optional[float] = None,
    designs: Optional[dict[str, float]] = None,
    polars: Optional[_Path] = None,
    karman_tsien: bool = False,
    critical_mach: bool = False,
    kappa: Optional[float] = None,
    wave_drag: Optional[float] = None,
    decamber: bool = False,
    extend_polars: bool = False,
    convergence: bool = False,
    trim_convergence: bool = False,
    whole_angles: bool = False,
    whole_angle_trim: bool = False,
    trailing_legs: bool = False,
    profile_drag: bool = True,
    body_velocity: bool = False,
    skip: bool = False,
) -> list[_Solved]: ...
@overload
def compare(first: _Solved, second: _Solved, case: Optional[int] = None, *, strips: bool = False) -> _Compared: ...
@overload
def compare(
    first: Union[list[_Solved], _Path],
    second: Union[_Solved, list[_Solved], _Path],
    case: Optional[int] = None,
    *,
    strips: bool = False,
) -> list[_Compared]: ...
@overload
def compare(
    first: _Solved, second: Union[list[_Solved], _Path], case: Optional[int] = None, *, strips: bool = False
) -> list[_Compared]: ...
def solve_table(
    path: _Path,
    case: Union[int,
    Sequence[int], None] = None,
    *,
    alpha: Optional[float] = None,
    beta: Optional[float] = None,
    mach: Optional[float] = None,
    controls: Optional[dict[str, float]] = None,
    cl: Optional[float] = None,
    velocity: Optional[float] = None,
    load_factor: Optional[float] = None,
    cm_zero: Union[str, Sequence[str], None] = None,
    roll_zero: Union[str, Sequence[str], None] = None,
    yaw_zero: Union[str, Sequence[str], None] = None,
    cg: Optional[float] = None,
    designs: Optional[dict[str, float]] = None,
    polars: Optional[_Path] = None,
    karman_tsien: bool = False,
    wave_drag: Optional[float] = None,
    trailing_legs: bool = False,
    profile_drag: bool = True,
    body_velocity: bool = False,
    skip: bool = False,
) -> dict[str, npt.NDArray[Any]]: ...
def grid(
    path: _Path,
    vary: Optional[Mapping[str, Union[Sequence[float], npt.NDArray[np.float64]]]] = None,
    *,
    states: Optional[_Path] = None,
    case: int = 1,
    derivatives: bool = False,
    printed_moments: bool = False,
    critical_mach: bool = False,
    kappa: Optional[float] = None,
    fast: bool = False,
    polars: Optional[_Path] = None,
    karman_tsien: bool = False,
    wave_drag: Optional[float] = None,
    cl: Optional[float] = None,
    velocity: Optional[float] = None,
    load_factor: Optional[float] = None,
    cm_zero: Union[str, Sequence[str], None] = None,
    roll_zero: Union[str, Sequence[str], None] = None,
    yaw_zero: Union[str, Sequence[str], None] = None,
    cg: Optional[float] = None,
    designs: Optional[dict[str, float]] = None,
    trailing_legs: bool = False,
    profile_drag: bool = True,
    body_velocity: bool = False,
    progress: Optional[_Progress] = None,
) -> dict[str, object]: ...
@overload
def hinge_moments(
    path: _Path,
    case: int = 1,
    *,
    alpha: Optional[float] = None,
    beta: Optional[float] = None,
    mach: Optional[float] = None,
    controls: Optional[dict[str, float]] = None,
    cl: Optional[float] = None,
    velocity: Optional[float] = None,
    load_factor: Optional[float] = None,
    cm_zero: Union[str, Sequence[str], None] = None,
    roll_zero: Union[str, Sequence[str], None] = None,
    yaw_zero: Union[str, Sequence[str], None] = None,
    cg: Optional[float] = None,
    designs: Optional[dict[str, float]] = None,
    polars: Optional[_Path] = None,
    karman_tsien: bool = False,
    kappa: Optional[float] = None,
    wave_drag: Optional[float] = None,
    trailing_legs: bool = False,
    profile_drag: bool = True,
    body_velocity: bool = False,
) -> _HingeMoments: ...
@overload
def hinge_moments(
    path: _Path,
    case: Optional[Sequence[int]],
    *,
    alpha: Optional[float] = None,
    beta: Optional[float] = None,
    mach: Optional[float] = None,
    controls: Optional[dict[str, float]] = None,
    cl: Optional[float] = None,
    velocity: Optional[float] = None,
    load_factor: Optional[float] = None,
    cm_zero: Union[str, Sequence[str], None] = None,
    roll_zero: Union[str, Sequence[str], None] = None,
    yaw_zero: Union[str, Sequence[str], None] = None,
    cg: Optional[float] = None,
    designs: Optional[dict[str, float]] = None,
    polars: Optional[_Path] = None,
    karman_tsien: bool = False,
    kappa: Optional[float] = None,
    wave_drag: Optional[float] = None,
    trailing_legs: bool = False,
    profile_drag: bool = True,
    body_velocity: bool = False,
    skip: bool = False,
) -> list[_HingeMoments]: ...
@overload
def survey(
    path: _Path,
    points: npt.ArrayLike,
    case: int = 1,
    *,
    alpha: Optional[float] = None,
    beta: Optional[float] = None,
    mach: Optional[float] = None,
    controls: Optional[dict[str, float]] = None,
    cl: Optional[float] = None,
    velocity: Optional[float] = None,
    load_factor: Optional[float] = None,
    cm_zero: Union[str, Sequence[str], None] = None,
    roll_zero: Union[str, Sequence[str], None] = None,
    yaw_zero: Union[str, Sequence[str], None] = None,
    cg: Optional[float] = None,
    designs: Optional[dict[str, float]] = None,
    trailing_legs: bool = False,
    profile_drag: bool = True,
    body_velocity: bool = False,
) -> _Survey: ...
@overload
def survey(
    path: _Path,
    points: npt.ArrayLike,
    case: Optional[Sequence[int]],
    *,
    alpha: Optional[float] = None,
    beta: Optional[float] = None,
    mach: Optional[float] = None,
    controls: Optional[dict[str, float]] = None,
    cl: Optional[float] = None,
    velocity: Optional[float] = None,
    load_factor: Optional[float] = None,
    cm_zero: Union[str, Sequence[str], None] = None,
    roll_zero: Union[str, Sequence[str], None] = None,
    yaw_zero: Union[str, Sequence[str], None] = None,
    cg: Optional[float] = None,
    designs: Optional[dict[str, float]] = None,
    trailing_legs: bool = False,
    profile_drag: bool = True,
    body_velocity: bool = False,
    skip: bool = False,
) -> list[_Survey]: ...
@overload
def pressures(
    path: _Path,
    case: int = 1,
    *,
    alpha: Optional[float] = None,
    beta: Optional[float] = None,
    mach: Optional[float] = None,
    controls: Optional[dict[str, float]] = None,
    cl: Optional[float] = None,
    velocity: Optional[float] = None,
    load_factor: Optional[float] = None,
    cm_zero: Union[str, Sequence[str], None] = None,
    roll_zero: Union[str, Sequence[str], None] = None,
    yaw_zero: Union[str, Sequence[str], None] = None,
    cg: Optional[float] = None,
    designs: Optional[dict[str, float]] = None,
    trailing_legs: bool = False,
    profile_drag: bool = True,
    body_velocity: bool = False,
) -> _Pressures: ...
@overload
def pressures(
    path: _Path,
    case: Optional[Sequence[int]],
    *,
    alpha: Optional[float] = None,
    beta: Optional[float] = None,
    mach: Optional[float] = None,
    controls: Optional[dict[str, float]] = None,
    cl: Optional[float] = None,
    velocity: Optional[float] = None,
    load_factor: Optional[float] = None,
    cm_zero: Union[str, Sequence[str], None] = None,
    roll_zero: Union[str, Sequence[str], None] = None,
    yaw_zero: Union[str, Sequence[str], None] = None,
    cg: Optional[float] = None,
    designs: Optional[dict[str, float]] = None,
    trailing_legs: bool = False,
    profile_drag: bool = True,
    body_velocity: bool = False,
    skip: bool = False,
) -> list[_Pressures]: ...
@overload
def shear(
    path: _Path,
    case: int = 1,
    *,
    alpha: Optional[float] = None,
    beta: Optional[float] = None,
    mach: Optional[float] = None,
    controls: Optional[dict[str, float]] = None,
    cl: Optional[float] = None,
    velocity: Optional[float] = None,
    load_factor: Optional[float] = None,
    cm_zero: Union[str, Sequence[str], None] = None,
    roll_zero: Union[str, Sequence[str], None] = None,
    yaw_zero: Union[str, Sequence[str], None] = None,
    cg: Optional[float] = None,
    designs: Optional[dict[str, float]] = None,
    polars: Optional[_Path] = None,
    karman_tsien: bool = False,
    kappa: Optional[float] = None,
    wave_drag: Optional[float] = None,
    trailing_legs: bool = False,
    profile_drag: bool = True,
    body_velocity: bool = False,
    torsion: Literal[False] = False,
) -> _Shear: ...
@overload
def shear(
    path: _Path,
    case: Optional[Sequence[int]],
    *,
    alpha: Optional[float] = None,
    beta: Optional[float] = None,
    mach: Optional[float] = None,
    controls: Optional[dict[str, float]] = None,
    cl: Optional[float] = None,
    velocity: Optional[float] = None,
    load_factor: Optional[float] = None,
    cm_zero: Union[str, Sequence[str], None] = None,
    roll_zero: Union[str, Sequence[str], None] = None,
    yaw_zero: Union[str, Sequence[str], None] = None,
    cg: Optional[float] = None,
    designs: Optional[dict[str, float]] = None,
    polars: Optional[_Path] = None,
    karman_tsien: bool = False,
    kappa: Optional[float] = None,
    wave_drag: Optional[float] = None,
    trailing_legs: bool = False,
    profile_drag: bool = True,
    body_velocity: bool = False,
    torsion: Literal[False] = False,
    skip: bool = False,
) -> list[_Shear]: ...
@overload
def shear(
    path: _Path,
    case: int = 1,
    *,
    alpha: Optional[float] = None,
    beta: Optional[float] = None,
    mach: Optional[float] = None,
    controls: Optional[dict[str, float]] = None,
    cl: Optional[float] = None,
    velocity: Optional[float] = None,
    load_factor: Optional[float] = None,
    cm_zero: Union[str, Sequence[str], None] = None,
    roll_zero: Union[str, Sequence[str], None] = None,
    yaw_zero: Union[str, Sequence[str], None] = None,
    cg: Optional[float] = None,
    designs: Optional[dict[str, float]] = None,
    polars: Optional[_Path] = None,
    karman_tsien: bool = False,
    kappa: Optional[float] = None,
    wave_drag: Optional[float] = None,
    trailing_legs: bool = False,
    profile_drag: bool = True,
    body_velocity: bool = False,
    torsion: Literal[True],
    at: Optional[float] = None,
) -> _ShearTorsion: ...
@overload
def shear(
    path: _Path,
    case: Optional[Sequence[int]],
    *,
    alpha: Optional[float] = None,
    beta: Optional[float] = None,
    mach: Optional[float] = None,
    controls: Optional[dict[str, float]] = None,
    cl: Optional[float] = None,
    velocity: Optional[float] = None,
    load_factor: Optional[float] = None,
    cm_zero: Union[str, Sequence[str], None] = None,
    roll_zero: Union[str, Sequence[str], None] = None,
    yaw_zero: Union[str, Sequence[str], None] = None,
    cg: Optional[float] = None,
    designs: Optional[dict[str, float]] = None,
    polars: Optional[_Path] = None,
    karman_tsien: bool = False,
    kappa: Optional[float] = None,
    wave_drag: Optional[float] = None,
    trailing_legs: bool = False,
    profile_drag: bool = True,
    body_velocity: bool = False,
    torsion: Literal[True],
    at: Optional[float] = None,
    skip: bool = False,
) -> list[_ShearTorsion]: ...
@overload
def loads(
    path: _Path,
    case: int = 1,
    *,
    q: float = 1.0,
    alpha: Optional[float] = None,
    beta: Optional[float] = None,
    mach: Optional[float] = None,
    controls: Optional[dict[str, float]] = None,
    cl: Optional[float] = None,
    velocity: Optional[float] = None,
    load_factor: Optional[float] = None,
    cm_zero: Union[str, Sequence[str], None] = None,
    roll_zero: Union[str, Sequence[str], None] = None,
    yaw_zero: Union[str, Sequence[str], None] = None,
    cg: Optional[float] = None,
    designs: Optional[dict[str, float]] = None,
    polars: None = None,
    couples: Literal[False] = False,
    per_strip: Literal[False] = False,
    trailing_legs: bool = False,
    profile_drag: bool = True,
    body_velocity: bool = False,
) -> _Loads: ...
@overload
def loads(
    path: _Path,
    case: Optional[Sequence[int]],
    *,
    q: float = 1.0,
    alpha: Optional[float] = None,
    beta: Optional[float] = None,
    mach: Optional[float] = None,
    controls: Optional[dict[str, float]] = None,
    cl: Optional[float] = None,
    velocity: Optional[float] = None,
    load_factor: Optional[float] = None,
    cm_zero: Union[str, Sequence[str], None] = None,
    roll_zero: Union[str, Sequence[str], None] = None,
    yaw_zero: Union[str, Sequence[str], None] = None,
    cg: Optional[float] = None,
    designs: Optional[dict[str, float]] = None,
    polars: None = None,
    couples: Literal[False] = False,
    per_strip: Literal[False] = False,
    trailing_legs: bool = False,
    profile_drag: bool = True,
    body_velocity: bool = False,
    skip: bool = False,
) -> list[_Loads]: ...
@overload
def loads(
    path: _Path,
    case: int = 1,
    *,
    q: float = 1.0,
    alpha: Optional[float] = None,
    beta: Optional[float] = None,
    mach: Optional[float] = None,
    controls: Optional[dict[str, float]] = None,
    cl: Optional[float] = None,
    velocity: Optional[float] = None,
    load_factor: Optional[float] = None,
    cm_zero: Union[str, Sequence[str], None] = None,
    roll_zero: Union[str, Sequence[str], None] = None,
    yaw_zero: Union[str, Sequence[str], None] = None,
    cg: Optional[float] = None,
    designs: Optional[dict[str, float]] = None,
    polars: _Path,
    karman_tsien: bool = False,
    kappa: Optional[float] = None,
    wave_drag: Optional[float] = None,
    couples: bool = False,
    per_strip: Literal[False] = False,
    trailing_legs: bool = False,
    profile_drag: bool = True,
    body_velocity: bool = False,
) -> _PolarLoads: ...
@overload
def loads(
    path: _Path,
    case: Optional[Sequence[int]],
    *,
    q: float = 1.0,
    alpha: Optional[float] = None,
    beta: Optional[float] = None,
    mach: Optional[float] = None,
    controls: Optional[dict[str, float]] = None,
    cl: Optional[float] = None,
    velocity: Optional[float] = None,
    load_factor: Optional[float] = None,
    cm_zero: Union[str, Sequence[str], None] = None,
    roll_zero: Union[str, Sequence[str], None] = None,
    yaw_zero: Union[str, Sequence[str], None] = None,
    cg: Optional[float] = None,
    designs: Optional[dict[str, float]] = None,
    polars: _Path,
    karman_tsien: bool = False,
    kappa: Optional[float] = None,
    wave_drag: Optional[float] = None,
    couples: bool = False,
    per_strip: Literal[False] = False,
    trailing_legs: bool = False,
    profile_drag: bool = True,
    body_velocity: bool = False,
    skip: bool = False,
) -> list[_PolarLoads]: ...
@overload
def loads(
    path: _Path,
    case: int = 1,
    *,
    q: float = 1.0,
    alpha: Optional[float] = None,
    beta: Optional[float] = None,
    mach: Optional[float] = None,
    controls: Optional[dict[str, float]] = None,
    cl: Optional[float] = None,
    velocity: Optional[float] = None,
    load_factor: Optional[float] = None,
    cm_zero: Union[str, Sequence[str], None] = None,
    roll_zero: Union[str, Sequence[str], None] = None,
    yaw_zero: Union[str, Sequence[str], None] = None,
    cg: Optional[float] = None,
    designs: Optional[dict[str, float]] = None,
    polars: None = None,
    couples: Literal[False] = False,
    per_strip: Literal[True],
    at: Optional[float] = None,
    trailing_legs: bool = False,
    profile_drag: bool = True,
    body_velocity: bool = False,
) -> _StripLoads: ...
@overload
def loads(
    path: _Path,
    case: Optional[Sequence[int]],
    *,
    q: float = 1.0,
    alpha: Optional[float] = None,
    beta: Optional[float] = None,
    mach: Optional[float] = None,
    controls: Optional[dict[str, float]] = None,
    cl: Optional[float] = None,
    velocity: Optional[float] = None,
    load_factor: Optional[float] = None,
    cm_zero: Union[str, Sequence[str], None] = None,
    roll_zero: Union[str, Sequence[str], None] = None,
    yaw_zero: Union[str, Sequence[str], None] = None,
    cg: Optional[float] = None,
    designs: Optional[dict[str, float]] = None,
    polars: None = None,
    couples: Literal[False] = False,
    per_strip: Literal[True],
    at: Optional[float] = None,
    trailing_legs: bool = False,
    profile_drag: bool = True,
    body_velocity: bool = False,
    skip: bool = False,
) -> list[_StripLoads]: ...
@overload
def loads(
    path: _Path,
    case: int = 1,
    *,
    q: float = 1.0,
    alpha: Optional[float] = None,
    beta: Optional[float] = None,
    mach: Optional[float] = None,
    controls: Optional[dict[str, float]] = None,
    cl: Optional[float] = None,
    velocity: Optional[float] = None,
    load_factor: Optional[float] = None,
    cm_zero: Union[str, Sequence[str], None] = None,
    roll_zero: Union[str, Sequence[str], None] = None,
    yaw_zero: Union[str, Sequence[str], None] = None,
    cg: Optional[float] = None,
    designs: Optional[dict[str, float]] = None,
    polars: _Path,
    karman_tsien: bool = False,
    kappa: Optional[float] = None,
    wave_drag: Optional[float] = None,
    couples: bool = False,
    per_strip: Literal[True],
    at: Optional[float] = None,
    trailing_legs: bool = False,
    profile_drag: bool = True,
    body_velocity: bool = False,
) -> _PolarStripLoads: ...
@overload
def loads(
    path: _Path,
    case: Optional[Sequence[int]],
    *,
    q: float = 1.0,
    alpha: Optional[float] = None,
    beta: Optional[float] = None,
    mach: Optional[float] = None,
    controls: Optional[dict[str, float]] = None,
    cl: Optional[float] = None,
    velocity: Optional[float] = None,
    load_factor: Optional[float] = None,
    cm_zero: Union[str, Sequence[str], None] = None,
    roll_zero: Union[str, Sequence[str], None] = None,
    yaw_zero: Union[str, Sequence[str], None] = None,
    cg: Optional[float] = None,
    designs: Optional[dict[str, float]] = None,
    polars: _Path,
    karman_tsien: bool = False,
    kappa: Optional[float] = None,
    wave_drag: Optional[float] = None,
    couples: bool = False,
    per_strip: Literal[True],
    at: Optional[float] = None,
    trailing_legs: bool = False,
    profile_drag: bool = True,
    body_velocity: bool = False,
    skip: bool = False,
) -> list[_PolarStripLoads]: ...
def sensitivities(
    path: _Path,
    paths: Union[str, Sequence[str]],
    *,
    tol: Optional[float] = None,
    columns: Optional[Sequence[str]] = None,
    sort: Optional[str] = None,
    top: Optional[int] = None,
    fast: Optional[bool] = None,
    doubled: bool = False,
) -> _Sensitivities: ...
def strip_polars(
    path: _Path,
    alpha: Union[float, Sequence[float]],
    case: int = 1,
    *,
    polars: Optional[_Path] = None,
    karman_tsien: bool = False,
    critical_mach: bool = False,
    kappa: Optional[float] = None,
    wave_drag: Optional[float] = None,
    designs: Optional[dict[str, float]] = None,
    trim_with_polars: bool = False,
) -> _StripPolars: ...
@overload
def stall_polar(
    path: _Path,
    alpha: Union[float, Sequence[float], _Floats],
    case: int = 1,
    *,
    polars: Optional[_Path] = None,
    mach: Optional[float] = None,
    beta: Optional[float] = None,
    controls: Optional[dict[str, float]] = None,
    designs: Optional[dict[str, float]] = None,
    karman_tsien: bool = False,
    kappa: Optional[float] = None,
    trim_with_polars: bool = False,
    induced_drag: Literal[False] = False,
    speed_polar: Literal[False] = False,
    own_speed: bool = False,
    damping: Literal[False] = False,
    autorotation: Literal[False] = False,
    cm_zero: None = None,
    cg: Optional[float] = None,
    extend_polars: bool = False,
    refine: bool = False,
    at_cl: Union[float, Sequence[float], None] = None,
    at_speed: Union[float, Sequence[float], None] = None,
) -> _StallPolar: ...
@overload
def stall_polar(
    path: _Path,
    alpha: Union[float, Sequence[float], _Floats],
    case: int = 1,
    *,
    polars: Optional[_Path] = None,
    mach: Optional[float] = None,
    beta: Optional[float] = None,
    controls: Optional[dict[str, float]] = None,
    designs: Optional[dict[str, float]] = None,
    karman_tsien: bool = False,
    kappa: Optional[float] = None,
    trim_with_polars: bool = False,
    induced_drag: bool = False,
    other_drag: Optional[float] = None,
    speed_polar: bool = False,
    own_speed: bool = False,
    damping: bool,
    autorotation: _Rolls = False,
    cm_zero: Optional[_Held] = None,
    cg: Optional[float] = None,
    extend_polars: bool = False,
    refine: bool = False,
    at_cl: Union[float, Sequence[float], None] = None,
    at_speed: Union[float, Sequence[float], None] = None,
) -> dict[str, Any]: ...
@overload
def stall_polar(
    path: _Path,
    alpha: Union[float, Sequence[float], _Floats],
    case: int = 1,
    *,
    polars: Optional[_Path] = None,
    mach: Optional[float] = None,
    beta: Optional[float] = None,
    controls: Optional[dict[str, float]] = None,
    designs: Optional[dict[str, float]] = None,
    karman_tsien: bool = False,
    kappa: Optional[float] = None,
    trim_with_polars: bool = False,
    induced_drag: bool,
    other_drag: Optional[float] = None,
    speed_polar: bool = False,
    own_speed: bool = False,
    damping: bool = False,
    autorotation: _Rolls = False,
    cm_zero: Optional[_Held] = None,
    cg: Optional[float] = None,
    extend_polars: bool = False,
    refine: bool = False,
    at_cl: Union[float, Sequence[float], None] = None,
    at_speed: Union[float, Sequence[float], None] = None,
) -> dict[str, Any]: ...
@overload
def stall_polar(
    path: _Path,
    alpha: Union[float, Sequence[float], _Floats],
    case: int = 1,
    *,
    polars: Optional[_Path] = None,
    mach: Optional[float] = None,
    beta: Optional[float] = None,
    controls: Optional[dict[str, float]] = None,
    designs: Optional[dict[str, float]] = None,
    karman_tsien: bool = False,
    kappa: Optional[float] = None,
    trim_with_polars: bool = False,
    induced_drag: bool = False,
    other_drag: Optional[float] = None,
    speed_polar: bool = False,
    own_speed: bool = False,
    damping: bool = False,
    autorotation: _Rolls,
    cm_zero: Optional[_Held] = None,
    cg: Optional[float] = None,
    extend_polars: bool = False,
    refine: bool = False,
    at_cl: Union[float, Sequence[float], None] = None,
    at_speed: Union[float, Sequence[float], None] = None,
) -> dict[str, Any]: ...
@overload
def stall_polar(
    path: _Path,
    alpha: Union[float, Sequence[float], _Floats],
    case: int = 1,
    *,
    polars: Optional[_Path] = None,
    mach: Optional[float] = None,
    beta: Optional[float] = None,
    controls: Optional[dict[str, float]] = None,
    designs: Optional[dict[str, float]] = None,
    karman_tsien: bool = False,
    kappa: Optional[float] = None,
    trim_with_polars: bool = False,
    induced_drag: bool = False,
    other_drag: Optional[float] = None,
    speed_polar: bool = False,
    own_speed: bool = False,
    damping: bool = False,
    autorotation: _Rolls = False,
    cm_zero: _Held,
    cg: Optional[float] = None,
    extend_polars: bool = False,
    refine: bool = False,
    at_cl: Union[float, Sequence[float], None] = None,
    at_speed: Union[float, Sequence[float], None] = None,
) -> dict[str, Any]: ...
# With several deflections of one control: a row for each, under its name.
@overload
def stall_polar(
    path: _Path,
    alpha: Union[float, Sequence[float], _Floats],
    case: int = 1,
    *,
    polars: Optional[_Path] = None,
    mach: Optional[float] = None,
    beta: Optional[float] = None,
    controls: Mapping[str, Union[float, Sequence[float], _Floats]],
    designs: Optional[dict[str, float]] = None,
    karman_tsien: bool = False,
    kappa: Optional[float] = None,
    trim_with_polars: bool = False,
    induced_drag: bool = False,
    other_drag: Optional[float] = None,
    speed_polar: bool = False,
    own_speed: bool = False,
    damping: bool = False,
    autorotation: _Rolls = False,
    cm_zero: Optional[_Held] = None,
    cg: Optional[float] = None,
    extend_polars: bool = False,
    refine: bool = False,
    at_cl: Union[float, Sequence[float], None] = None,
    at_speed: Union[float, Sequence[float], None] = None,
    each: bool = False,
) -> dict[str, Any]: ...
# With several places of the center of gravity: a row for each, under `X_cg`.
@overload
def stall_polar(
    path: _Path,
    alpha: Union[float, Sequence[float], _Floats],
    case: int = 1,
    *,
    polars: Optional[_Path] = None,
    mach: Optional[float] = None,
    beta: Optional[float] = None,
    controls: Optional[dict[str, float]] = None,
    designs: Optional[dict[str, float]] = None,
    karman_tsien: bool = False,
    kappa: Optional[float] = None,
    trim_with_polars: bool = False,
    induced_drag: bool = False,
    other_drag: Optional[float] = None,
    speed_polar: bool = False,
    own_speed: bool = False,
    damping: bool = False,
    autorotation: _Rolls = False,
    cm_zero: Optional[_Held] = None,
    cg: Union[Sequence[float], _Floats],
    extend_polars: bool = False,
    refine: bool = False,
    at_cl: Union[float, Sequence[float], None] = None,
    at_speed: Union[float, Sequence[float], None] = None,
    each: bool = False,
) -> dict[str, Any]: ...
@overload
def modes(
    path: _Path,
    case: int = 1,
    *,
    levels: Optional[str] = None,
    mass_sensitivities: bool = False,
    conditions: bool = False,
    eispack: bool = False,
    polars: None = None,
    velocity: Optional[float] = None,
    cl: Optional[float] = None,
    cm_zero: Union[str, Sequence[str], None] = None,
    roll_zero: Union[str, Sequence[str], None] = None,
    yaw_zero: Union[str, Sequence[str], None] = None,
    cg: Optional[float] = None,
    designs: Optional[Mapping[str, float]] = None,
    rate_terms: bool = False,
    lag: Optional[Literal["x", "along"]] = None,
    lag_pairs: Optional[Sequence[tuple[str, str]]] = None,
    approximate: bool = False,
    matrices: bool = False,
    cg_margin: bool = False,
    margins: Optional[tuple[float, float]] = None,
    apparent_about_cg: bool = False,
    fresh: bool = False,
    shapes: bool = False,
    closed_forms: bool = False,
    trailing_legs: bool = False,
    profile_drag: bool = True,
    body_velocity: bool = False,
) -> _ModesCase: ...
@overload
def modes(
    path: _Path,
    case: int = 1,
    *,
    levels: Optional[str] = None,
    mass_sensitivities: bool = False,
    conditions: bool = False,
    eispack: bool = False,
    polars: _Path,
    karman_tsien: bool = False,
    kappa: Optional[float] = None,
    wave_drag: Optional[float] = None,
    velocity: Optional[float] = None,
    cl: Optional[float] = None,
    cm_zero: Union[str, Sequence[str], None] = None,
    roll_zero: Union[str, Sequence[str], None] = None,
    yaw_zero: Union[str, Sequence[str], None] = None,
    cg: Optional[float] = None,
    designs: Optional[Mapping[str, float]] = None,
    matrices: bool = False,
    cg_margin: bool = False,
    margins: Optional[tuple[float, float]] = None,
    apparent_about_cg: bool = False,
    shapes: bool = False,
    closed_forms: bool = False,
    trailing_legs: bool = False,
    profile_drag: bool = True,
    body_velocity: bool = False,
) -> _PolarModesCase: ...
@overload
def modes(
    path: _Path,
    case: Optional[Sequence[int]],
    *,
    levels: Optional[str] = None,
    mass_sensitivities: bool = False,
    conditions: bool = False,
    eispack: bool = False,
    polars: None = None,
    velocity: Optional[float] = None,
    cl: Optional[float] = None,
    cm_zero: Union[str, Sequence[str], None] = None,
    roll_zero: Union[str, Sequence[str], None] = None,
    yaw_zero: Union[str, Sequence[str], None] = None,
    cg: Optional[float] = None,
    designs: Optional[Mapping[str, float]] = None,
    rate_terms: bool = False,
    lag: Optional[Literal["x", "along"]] = None,
    lag_pairs: Optional[Sequence[tuple[str, str]]] = None,
    approximate: bool = False,
    matrices: bool = False,
    cg_margin: bool = False,
    margins: Optional[tuple[float, float]] = None,
    apparent_about_cg: bool = False,
    fresh: bool = False,
    shapes: bool = False,
    closed_forms: bool = False,
    trailing_legs: bool = False,
    profile_drag: bool = True,
    body_velocity: bool = False,
    skip: bool = False,
) -> list[_ModesCase]: ...
@overload
def modes(
    path: _Path,
    case: Optional[Sequence[int]],
    *,
    levels: Optional[str] = None,
    mass_sensitivities: bool = False,
    conditions: bool = False,
    eispack: bool = False,
    polars: _Path,
    karman_tsien: bool = False,
    kappa: Optional[float] = None,
    wave_drag: Optional[float] = None,
    velocity: Optional[float] = None,
    cl: Optional[float] = None,
    cm_zero: Union[str, Sequence[str], None] = None,
    roll_zero: Union[str, Sequence[str], None] = None,
    yaw_zero: Union[str, Sequence[str], None] = None,
    cg: Optional[float] = None,
    designs: Optional[Mapping[str, float]] = None,
    matrices: bool = False,
    cg_margin: bool = False,
    margins: Optional[tuple[float, float]] = None,
    apparent_about_cg: bool = False,
    shapes: bool = False,
    closed_forms: bool = False,
    trailing_legs: bool = False,
    profile_drag: bool = True,
    body_velocity: bool = False,
    skip: bool = False,
) -> list[_PolarModesCase]: ...
def response(
    path: _Path,
    case: int = 1,
    *,
    step: float,
    control: Optional[str] = None,
    gust: Optional[Literal["u", "v", "w"]] = None,
    doublet: Optional[float] = None,
    time: float = 10.0,
    dt: float = 0.1,
    degrees: bool = False,
    damper: Optional[tuple[str, str, float]] = None,
    washout: Optional[float] = None,
    servo: Optional[float] = None,
    designs: Optional[Mapping[str, float]] = None,
    approximate: bool = False,
    rate_terms: bool = False,
    lag: Optional[Literal["x", "along"]] = None,
    lag_pairs: Optional[Sequence[tuple[str, str]]] = None,
    polars: Optional[_Path] = None,
    karman_tsien: bool = False,
    kappa: Optional[float] = None,
    wave_drag: Optional[float] = None,
    trailing_legs: bool = False,
    profile_drag: bool = True,
    body_velocity: bool = False,
) -> dict[str, _Floats]: ...
# `frequency` is float64 and each state complex128.
def frequency_response(
    path: _Path,
    frequencies: Union[float, Sequence[float], _Floats],
    case: int = 1,
    *,
    control: Optional[str] = None,
    gust: Optional[Literal["u", "v", "w"]] = None,
    designs: Optional[Mapping[str, float]] = None,
    approximate: bool = False,
    rate_terms: bool = False,
    lag: Optional[Literal["x", "along"]] = None,
    lag_pairs: Optional[Sequence[tuple[str, str]]] = None,
    polars: Optional[_Path] = None,
    karman_tsien: bool = False,
    kappa: Optional[float] = None,
    wave_drag: Optional[float] = None,
    trailing_legs: bool = False,
    profile_drag: bool = True,
    body_velocity: bool = False,
) -> dict[str, npt.NDArray[Any]]: ...
def frequency_summary(
    path: _Path,
    frequencies: Union[float, Sequence[float], _Floats, None] = None,
    case: int = 1,
    *,
    control: Optional[str] = None,
    gust: Optional[Literal["u", "v", "w"]] = None,
    designs: Optional[Mapping[str, float]] = None,
    approximate: bool = False,
    rate_terms: bool = False,
    lag: Optional[Literal["x", "along"]] = None,
    lag_pairs: Optional[Sequence[tuple[str, str]]] = None,
    polars: Optional[_Path] = None,
    karman_tsien: bool = False,
    kappa: Optional[float] = None,
    wave_drag: Optional[float] = None,
    trailing_legs: bool = False,
    profile_drag: bool = True,
    body_velocity: bool = False,
) -> dict[str, _FrequencySummary]: ...
def loop_margins(
    path: _Path,
    control: str,
    state: Literal["u", "w", "q", "theta", "v", "p", "r", "phi", "x", "y", "z", "psi"],
    gain: float,
    case: int = 1,
    *,
    frequencies: Union[float, Sequence[float], _Floats, None] = None,
    degrees: bool = False,
    washout: Optional[float] = None,
    servo: Optional[float] = None,
    designs: Optional[Mapping[str, float]] = None,
    approximate: bool = False,
    rate_terms: bool = False,
    lag: Optional[Literal["x", "along"]] = None,
    lag_pairs: Optional[Sequence[tuple[str, str]]] = None,
    polars: Optional[_Path] = None,
    karman_tsien: bool = False,
    kappa: Optional[float] = None,
    wave_drag: Optional[float] = None,
    trailing_legs: bool = False,
    profile_drag: bool = True,
    body_velocity: bool = False,
) -> _LoopMargins: ...
# `velocity`, `mass`, `X_cg` or `gain` is float64, `eigenvalues` complex128, a row per value,
# and `names` a list per value; with `trim_each`, or `cg` and polars, also `trims`, a dict per value, and
# with `crossings` a list of `value`, `name`, `frequency` and `turns`, and `meetings`, a list of `value`, `re`,
# `oscillation`, `reals` (two names) and `does` ("parts" or "joins"); with `levels` the levels, as `names`,
# and with both `level_changes`, a list of `value`, `name`, `from` and `to`.
def locus(
    path: _Path,
    case: int = 1,
    *,
    speed: Union[Sequence[float], _Floats, None] = None,
    mass: Union[Sequence[float], _Floats, None] = None,
    cg: Union[Sequence[float], _Floats, None] = None,
    gain: Union[Sequence[float], _Floats, None] = None,
    control: Optional[str] = None,
    state: Optional[Literal["u", "w", "q", "theta", "v", "p", "r", "phi", "x", "y", "z", "psi"]] = None,
    degrees: bool = False,
    washout: Optional[float] = None,
    servo: Optional[float] = None,
    level: bool = False,
    designs: Optional[Mapping[str, float]] = None,
    approximate: bool = False,
    rate_terms: bool = False,
    lag: Optional[Literal["x", "along"]] = None,
    lag_pairs: Optional[Sequence[tuple[str, str]]] = None,
    polars: Optional[_Path] = None,
    karman_tsien: bool = False,
    kappa: Optional[float] = None,
    wave_drag: Optional[float] = None,
    trailing_legs: bool = False,
    profile_drag: bool = True,
    body_velocity: bool = False,
    trim_each: bool = False,
    crossings: bool = False,
    levels: Optional[str] = None,
    eig: Optional[_Path] = None,
    force: bool = False,
) -> dict[str, Any]: ...
def write_eig(
    answers: Union[_ModesCase, _PolarModesCase, Sequence[_ModesCase], Sequence[_PolarModesCase]],
    path: _Path,
    *,
    title: str = "",
    force: bool = False,
) -> None: ...
def write_csv(columns: _Columns, path: _Path, *, force: bool = False) -> None: ...
def compare_tables(first: Union[_Path, _Columns], second: Union[_Path, _Columns]) -> _ComparedTables: ...
@overload
def read_csv(path: _Path) -> dict[str, object]: ...
@overload
def read_csv(*, text: str) -> dict[str, object]: ...
@overload
def sweep_summary(path: Union[_Path, _Columns], *, where: Union[str, Sequence[str], None] = None) -> _SweepSummary: ...
@overload
def sweep_summary(*, text: str, where: Union[str, Sequence[str], None] = None) -> _SweepSummary: ...
@overload
def sweep_best(
    path: Union[_Path, _Columns],
    column: str,
    *,
    greatest: bool = False,
    per: Optional[str] = None,
    between: bool = False,
    where: Union[str, Sequence[str], None] = None,
) -> _SweepBest: ...
@overload
def sweep_best(
    *,
    column: str,
    text: str,
    greatest: bool = False,
    per: Optional[str] = None,
    between: bool = False,
    where: Union[str, Sequence[str], None] = None,
) -> _SweepBest: ...
@overload
def sweep_first(
    path: Union[_Path, _Columns],
    column: str,
    value: float,
    *,
    per: Optional[str] = None,
    between: bool = False,
    where: Union[str, Sequence[str], None] = None,
) -> _SweepFirst: ...
@overload
def sweep_first(
    *,
    column: str,
    value: float,
    text: str,
    per: Optional[str] = None,
    between: bool = False,
    where: Union[str, Sequence[str], None] = None,
) -> _SweepFirst: ...
