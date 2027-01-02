# volar (Python)

```
pip install volar
```

installs the last release from [PyPI](https://pypi.org/project/volar/)
(wheels for Linux, Windows and macOS, Python 3.9 or later); the module is
`volar` too. What was added since that release needs a build from the
[repository](https://github.com/KAISHI0424/VOLAR), at the end of this page;
the pages linked here are for that newest state. `volar.__version__` tells which
one you have.

New to VOLAR? [VOLAR from Python, step by step](https://github.com/KAISHI0424/VOLAR/blob/main/docs/python.md) goes from
the installation to a trimmed airplane, its stability and a sweep, and
[the list of all pages](https://github.com/KAISHI0424/VOLAR/blob/main/docs/README.md) has the rest.

VOLAR from Python: load a configuration (`volar.load` gives a
`volar.Model`), prepare a setup about a run case's Mach number and
reference point (`Model.prepare` gives a `volar.Prepared`), and evaluate
states on it.

```python
import volar
model = volar.load("plane.avl")        # plane.run and plane.mass beside it
setup = model.prepare(case=1)         # the run case's Mach, CG and CDo
out = setup.evaluate(alpha=0.05, beta=0.0, wrot=[0, 0, 0], delcon=[0, 0, 0])
out["CL"], out["Cm"]                  # volar.OUTPUTS: CL CD CY Cl Cm Cn CLff CDff CYff e
setup.evaluate_batch([{"alpha": a} for a in (0.0, 0.05, 0.1)])
```

Each answer holds two lifts, here as in `volar.solve`'s `totals`: `CL`, from the
forces on the vortices (AVL's `CLtot`), and `CLff`, from the wake far behind. They
differ a little, more at a high angle of attack: `b737.avl` at 8 degrees has 1.2617
and 1.2761. Take `CLff` with the induced drag `CDff` and `e`, and `CL` with the
moments and the derivatives.

`model.prepare(designs={"twist": 1.5})` sets design variables (the model's
`DESIGN` lines, whose names are `model.designs`) for everything the setup
solves, as the programs' `--design`; the others are zero. For one state,
`setup.evaluate(alpha=0.05, designs={"twist": 1.5})` sets them on top of the
setup's, as do `evaluate_arrays`, `derivatives` and a state's `"designs"` in
the batches: `setup.evaluate_batch({"designs": {"twist": twists}})` is a sweep
of the twist.

`model.prepare(trailing_legs=True, profile_drag=False, body_velocity=True)`
switches the force options of AVL's OPER menu (its `O` menu's T, V and N) for
everything the setup solves: count the forces on the vortices' trailing legs
too, leave out the drag of the `CDCL` polars, and let the bound legs see the
bodies' velocity. `volar.solve`, `solve_table`, `derivatives`, `loads`,
`hinge_moments`, `shear`, `survey`, `pressures`, `grid`, `modes`, `response`,
`frequency_response`, `frequency_summary`, `loop_margins` and `locus` take the same three, as the programs'
`--trailing-legs`, `--no-profile-drag` and `--body-velocity`. `profile_drag=False` doesn't go
with `polars=`, nor any of them with `solve`'s `convergence=True` or
`setup.stall`.

`setup.evaluate_arrays(...)` takes the same state and returns
numpy arrays: each strip's `le` (N, 3) and `chord`, `area`, `c_cl`, `ai`,
`cl_norm`, `cl`, `cd`, `cdv`, `cm_c4`, `cm_LE`, `xcp` as `volar solve
--json` names them per strip, `surface` (the strip's surface, from 0),
one entry per vortex of `dcp`, `gamma` (the circulation over the
flight speed), `vortex_point` and `vortex_force` (N, 3: the bound leg's
midpoint and the force there per unit dynamic pressure, `volar loads`'
surface loads), and `outputs` (`evaluate`'s dict).

`setup.trim(case=2)` trims a run case as `volar solve` does, bit
for bit, at the setup's Mach number, reference point and CDo: it starts
from a fresh state and moves alpha, beta, the rates and the controls until
each of the run case's constraints holds. Without `case` it trims the run
case the setup was prepared for. The dict it returns holds

- `state`: the trimmed `alpha`, `beta`, `wrot` and `delcon`, so
  `setup.evaluate(**setup.trim()["state"])` solves it again;
- `outputs`: `evaluate`'s dict at that state;
- `iterations`: how many Newton steps it took.

`setup.trim(cl=0.5)` trims to that lift coefficient and
`setup.trim(alpha=0.05)` at that angle of attack (radians) instead of what
the run case drives alpha by, as `volar trim --cl` and `--alpha` (in
degrees) do; its other constraints stay.

`setup.trim(polars="test.polars")` trims with a side file's section
polars ([docs/polars.md](https://github.com/KAISHI0424/VOLAR/blob/main/docs/polars.md)), their drag and moments taking part, as `volar trim --polars` does,
at the Reynolds numbers of the run case's velocity and density. The dict
then has `clamped` too: the strips that read their table past an edge
(`strip` from 1, and whether in `cl`, `reynolds` or `mach`), which a
`UserWarning` names as well; and `re_range` and `re_range_at` and
`swept`, as `volar.solve` gives them. `setup.evaluate`,
`evaluate_batch` and `evaluate_arrays` take `polars=` too, at the
Reynolds numbers of the setup's run case, equal to `volar grid --polars`;
each dict then has the same four keys, and a warning from `evaluate_batch`
names the state's index. All four, and `volar.modes`, take
`karman_tsien=True` and `kappa=` as `volar.solve` does;
`volar.strip_polars` takes `karman_tsien=True`, and `critical_mach=True`
(with `kappa=`) for a column `mcr`, each row's critical Mach number.

`setup.stall(np.radians(np.linspace(0, 16, 17)), polars="stall.polars")`
is the lift curve past stall, `volar stall`'s: every strip's lift held
to its section polar by decambering ([docs/stall.md](https://github.com/KAISHI0424/VOLAR/blob/main/docs/stall.md)),
at each angle in turn, so begin below stall. Its dict holds numpy arrays,
angles in radians: `CL`, the lattice's own `CL_lattice` and the profile drag
`CDvis` per angle; `cl`, `cd` (the polar's at the angle the section sees),
`decambering`, `alpha_eff` and `stalled` per angle and strip; and
`alpha_stall` per strip. `CLmax` and `onset` say where the lift peaks and where
stall starts. An angle without a solution has NaN and its reason in `message`.
`karman_tsien=True` and `kappa=` are for polars measured at Mach 0, and
`induced_drag=True` adds `CDind`, the induced drag of the strips' lift, and
`best_glide`, the largest `CL / (CDvis + CDind)` with its angle (and between the
angles given, `refined`, with `refine=True`; the path down is
`math.degrees(math.atan(1 / best["CL/CD"]))` steep, 2.44 degrees at 23.43), `other_drag=0.02` counts the drag of a fuselage or a landing
gear in that glide too, and with the mass, the gravity and the density of a run
case or a mass file `best["speed"]` is how fast to fly it and `best["sink"]` how
fast it loses height, and `least_sink` the glide that stays up longest (`speed_polar=True` has both at
every angle, the arrays `speed` and `sink`: a glider's speed polar). `own_speed=True` reads polars given at
several Reynolds or Mach numbers at the speed of each angle instead of the run case's. `at_cl=0.8` adds `at_CL`, the
angle that carries this lift with the drag and the moment there, and
`damping=True` adds the roll damping `Clp` and each control's rolling moment
per degree, `Cl_d(NAME)`, and the yawing moments `Cnp` and `Cn_d(NAME)` of the
same roll and controls, and both moments of a yaw rate, `Clr` and `Cnr`, per angle;
`roll_reversals` (and `roll_reversals_down` for a wing that stalls upside down)
then says from which angles on a roll drives itself and each control rolls the
other way than below stall. `autorotation=True` adds the steady roll
rate p'b/2V that a dropped wing settles at past stall, `p'b/2V_right` and
`p'b/2V_left`, and the rate from which such a roll drives itself, `from_right`
and `from_left`, NaN where every roll dies out, the yawing moments in those two
rolls, `Cn_right` and `Cn_left`, and `autorotation_from`, the
least angle from which on every angle given has such a rate (or None). For a
wing that stalls upside down, `CLmin` is the least lift and
`autorotation_down_from` the largest angle from which on down it rolls;
`stalled_down` and `onset_down` are `stalled` and `onset` for strips past their
polar's least lift, on a tail with a download too.
`autorotation="all"` also lists the faster rates that a harder push takes the
wing to, `faster_right` and `faster_left`, per angle as pairs of the rate to
push past and the one it then settles at, and the yawing moments in those rolls,
`faster_Cn_right` and `faster_Cn_left`.
`cm_zero="elevator"` has the elevator hold the pitching moment at zero at every
angle, so that `CLmax` is a lift the airplane can hold; its deflections
(degrees) are `trim(elevator)`, and where it can't at some angle, a UserWarning
says between which it does and why not further. With its stops,
`cm_zero=("elevator", -25, 15)`, `stops` has the largest lift that it holds
between them, `CLmax`, and the angles `from` and `to` where it stays there.
`deflections={"flap": [0, 10, 20]}` solves a curve for each of these deflections
of one control, side by side, and gives a list with the dict of each.
`xyz_ref=[[0.2, 0, 0], [0.4, 0, 0]]` does so for several places of the center of
gravity.

When a run case can't be trimmed, AVL's reason (`Cannot trim.  Alpha too
large.  a = ...` or `Trim convergence failed`) comes back like this:

| Functions | What you get |
|-----------|--------------|
| `solve`, `solve_table`, `derivatives`, `modes`, `response`, `frequency_response`, `frequency_summary`, `loop_margins`, `locus`, `hinge_moments`, `shear`, `loads`, `survey`, `pressures`, `strip_polars`, `stall_polar`, `grid` | `ValueError` with the program's message, `run case 2 of wing.run: Cannot trim. ...` |
| `Prepared.trim` | `ValueError` with the message, `run case 2: Cannot trim. ...` |
| `sweep`, `sweep_csv`, `rerun_failed` | the point's row without outputs, the reason in `error` |
| `sensitivities` | the path's `derivatives` None, the reason in its `error` |
| `Model.prepare`, `Prepared.evaluate`, `Prepared.evaluate_batch`, `Prepared.evaluate_arrays`, `Prepared.derivatives`, `Prepared.derivatives_batch`, `Prepared.stall` | no error: they trim nothing |

With several cases (`case=None` or a list) one such case ends the whole call,
where the program's `--json` leaves it out and lists it in `skipped`. With
`skip=True` the functions that take several cases leave it out too, with a
UserWarning that has the message; only when no case is left do they raise the
first one's ValueError.

Sweep files ([docs/sweep.md](https://github.com/KAISHI0424/VOLAR/blob/main/docs/sweep.md)) run from Python too:
`volar.sweep_csv("sweep.toml")` is the CSV `volar sweep` writes, byte for
byte, and `volar.sweep("sweep.toml")` the same table as columns, ready for
`pandas.DataFrame(volar.sweep("sweep.toml"))`: each column a float64 numpy
array (NaN in a failed point's outputs) and `error` a list (None for a
solved point). Both take `fast=True` or `fast=False` to override the
file's `fast` key, and `progress=callable`, called with the points
done and their total as they are solved (`progress=lambda n, of: print(n,
of)`, or a progress bar's update); an exception it raises stops the sweep, as
Ctrl-C does. `volar.sweep_points("sweep.toml")` checks the
file as `volar sweep --dry-run` does and returns its `parameters`, its
`points` (a numpy array, one row per point) and the `model`, `mass` and
`run` paths it reads, with the `geometries` and `design_sets` the
points make and the `levels` dict when `[output]` has
`hq_category` and `hq_class`, solving nothing; with `[[derived]]` tables
also `derived`, their `paths` and their values as `points`, one
row per point; `volar.sweep_models("sweep.toml", "folder")` writes the
model of each geometry as an `.avl` file that AVL opens, with the files it
needs, and returns which point has which (`columns`, `points` and
`models`); `volar.RUN_CASE_NAMES` lists the
run-case names a parameter may set besides the model's own names, and
`volar.MODE_COLUMNS` the `[output]` mode columns.
`volar.sweep_summary("out.csv")`
returns the summary of a CSV a sweep wrote, as `volar sweep
--summary CSV --json` prints it (`solved`, `failed`, `failed_rows` and each
column's `least` and `greatest` as `(value, row)` tuples, rows from 1);
`volar.sweep_summary(text=csv_text)` summarises `sweep_csv`'s text
without a file, `volar.sweep_best("out.csv", "CD", per="CL")`
gives the row with the least CD for each CL, as `volar sweep --summary CSV
--best` does, and with `between=True` where the parabola through that row and
the two beside it is least, as `--between` (these three also take the columns `volar.sweep` or
`volar.grid` returned, in place of the path), `volar.sweep_first("out.csv", "past_mcr", 0)` the first
row where an output reaches a value, as `--first past_mcr=0` does (with
`between=True` also the parameter's value on the straight line from
the row before, as `--between`); with `where="Mach = 0.3"`, or a list of such
conditions, the three look only at the rows that fit, as `--where`;
`volar.write_csv(columns, "out.csv")` writes those columns (or a DataFrame of
them) as the CSV the programs write, keeping a file that is there unless
`force=True`, `volar.read_csv("out.csv")` reads such a file's columns back,
and
`volar.sweep(path, summary=True)` returns the
pair `(columns, summary)`. `volar.sweep_csv(path, points=[[...], ...])`
runs only the given points, and `volar.rerun_failed(path, csv)`
returns a CSV's text with its failed rows solved again, as `volar sweep
FILE --rerun-failed CSV` writes it; `volar.failed_parameters(path)` gives
its failed points as `[[parameter]]` tables to paste into a sweep file.
`volar.modes("plane.avl", 1)` returns run case 1's modes as `volar modes
--json` gives them (eigenvalues, eigenvectors, names, time scales; with
`levels="A,IIL"`, `mass_sensitivities=True`, `conditions=True` or
`eispack=True` as the options of the same names). `polars="test.polars"`
trims each case with a side file's section polars first, as `volar
modes --polars` does, and the dict says with `clamped`, `re_range`,
`re_range_at` and `swept` how the tables were read. `velocity=40`
trims the case for level flight at that speed first (in the .mass file's
units), or `cl=0.6` to that lift coefficient, as `volar modes --velocity`
and `--cl` do, so a loop over speeds needs no run files
(`volar.track_modes(answers)` then says which mode of each answer goes on
from which, for a root-locus plot, and `volar.write_eig(answers, "cg.eig")`
writes them as AVL's eigenvalue file, for the `D` of AVL's MODE menu);
`cg_margin=True` adds how far aft the CG can move before another mode
turns unstable, and which `mode`, as `volar modes --cg-margin` finds it, and
`margins=(1, 0)` how far each derivative, the mass and each inertia can shrink
before one does, and which `mode`, as `volar modes --margins 1,0`;
`apparent_about_cg=True` takes the air's apparent inertia about the
CG instead of the `.avl` file's origin, as `volar modes --apparent-about-cg`
does;
`fresh=True` trims each case from a session of its own instead of AVL's one
session for the whole run file, as `volar modes --fresh` does, and
`shapes=True` adds the size and phase of every state in each mode (`shape`),
as `volar modes --shapes` does;
`closed_forms=True` the textbook's formula for each mode beside it (`closed_form`), as
`volar modes --closed-forms` does (`closed_form_limits` says where they are of little
use, as in a steep turn); a case with two oscillations of one name, as a
steady sideslip can have, has `same_name` too, which says which of them that
formula is nearest to;
`cm_zero="elevator"` (also `roll_zero` and `yaw_zero`, a name or a
list) trims that control to zero moment too, and `designs={"twist": 1.5}`
sets design variables, as AVL's MODE keeps those OPER sets.
`cg=0.2` puts the center of gravity at that x, as `volar modes --cg` does. `rate_terms=True` adds
the alpha-dot and beta-dot terms of the lagged wake (`lag="along"` or
`lag_pairs=[("WING", "STAB")]` choose the lags) and `approximate=True` takes
Etkin's approximate equations, as `volar modes`' options do. With `rate_terms`
each mode's `without_rate_terms` has its root, frequency and damping before
the terms.
`matrices=True` adds the case's state-space system, as `volar modes
--system FILE --json` does: `m = case["matrices"]`, then
`numpy.array(m["a"])` and `numpy.array(m["b"])`, their rows and columns named
by `m["states"]` and `m["controls"]` (deflections in degrees). `case=[1, 3]` returns
a list of those cases' dicts (each case once, in run-file order, as
`volar modes --case 3,1` lists them) and `case=None` one for every
run case.
Where the vortex cores of a wing's wake reach the tail they can move the neutral point,
and the short period with it. `volar modes` says so on stderr; `volar.modes` doesn't,
because it would have to solve the case twice.
`volar.derivatives("vanilla.avl", 1, wake_cores=True)` has the numbers: a neutral point
at 0.678 as AVL has it, and at 0.755 without the cores.
`volar.response("plane.avl", control="elevator", step=1)` returns the time
history after a control step, as `volar response` writes it: a dict of numpy
arrays, `t` in seconds and the changes of `u`, `w`, `q`, `theta`, `v`, `p`,
`r`, `phi`, `x`, `y`, `z` and `psi` from the trimmed state (radians, or with
`degrees=True` degrees, named `q_deg` and so on). `doublet=0.5` holds the step
for half a second and its negative for another half; `gust="w"` in place of
`control` moves the air along a body axis at `step` instead.
`damper=("rudder", "r", -20)` puts a yaw damper to work besides, the loop of
`volar.loop_margins` below, and adds how far it turns the rudder as `damper`; `washout=1`
gives it a washout filter and `servo=0.1` a rudder that lags behind it. `time=10` and
`dt=0.1` set the times, and the options that build the system (`designs`,
`approximate`, `rate_terms`, `lag`, `lag_pairs`, `polars` and those that go with
it) are those of `volar.modes`.
`volar.frequency_response("plane.avl", w, control="elevator")` returns how the
same states answer a sine of the control at the frequencies `w` (rad/s, one or
a list), or of the air with `gust=`: `frequency` and a complex array per state,
the change per degree (or per unit of the air's velocity), so
`20 * numpy.log10(abs(r["q"]))` and `numpy.angle(r["q"], deg=True)` are the
Bode plot of the pitch rate. `volar.frequency_summary("plane.avl",
control="elevator")["q"]` gives that plot's `slowest_gain`, `peak_gain`,
`peak_frequency` and `bandwidth` (rad/s, 3 dB below the slowest gain) without
drawing it, as `volar bode --summary` does. `volar.loop_margins("plane.avl",
"elevator", "q", -0.5)` gives the gain and phase margins of the damper in which
the elevator moves by 0.5 times the pitch rate (minus the gain), and in `closed_loop`
whether the airplane is `stable` with it, as `volar bode --loop q=-0.5` does; `washout=4`
puts a washout filter of 4 seconds into the loop, which lets a rate that lasts through,
and `servo=0.1` the lag of a control that takes 0.1 seconds to follow.
`volar.locus("plane.avl", speed=numpy.linspace(10, 30, 21))` follows the modes'
eigenvalues over the flight speed as `volar locus` does (`level=True` in level
flight), or with `mass=` over the mass, with `cg=` over the place of the center of
gravity (the run case's `X_cg`, trimmed again at each), or with `gain=`, `control=` and `state=`
over the gain of `loop_margins`' damper (with `washout=` and `servo=` one mode more each, the `filter` and the `servo`): `velocity`, `mass`, `X_cg` or `gain`, and `eigenvalues`,
a complex array of a row per value and a column per mode, NaN where a mode has
none, and `names`, a list per row of what mode each column is there. `plot(e.real, e.imag)` draws the root locus, a line per mode. With
`polars=FILE` and `trim_each=True` each speed is trimmed again, as the polars'
Reynolds numbers change with it, and `trims` says what each trim read of them.
`crossings=True` finds the critical speed, mass, center of gravity or gain: `crossings` has a dict per
place where a mode turns unstable or stable, with its `value` and the mode's `name`,
and `meetings` one per place where an oscillation parts into two modes without a
swing or two such modes join into one, with the root `re` that they share there.
`levels="B,I"` gives each mode's MIL-F-8785C level at each value, as `names` its name; with
both, `level_changes` says at which `value` a mode goes `from` one level `to` another.
`eig="locus.eig"` also writes the rows as AVL's eigenvalue file, a run case per
row, for the `D` of AVL's MODE menu (`force=True` replaces a file).
`volar.derivatives("plane.avl", 1)` returns run case 1's stability
and control derivatives as `volar derivs --json` gives them:
`["derivatives"]["CLa"]`, `["neutral_point"]`, `["static_margin"]` (the way
from the center of gravity to it, over Cref), `["spiral"]` and a dict per
control. `by_surface=True` adds what each surface and body gives of them, as
`volar derivs --by-surface` does. `per_g=True` adds how many degrees each control turns
for one g more in a pull-up, and the maneuver point: `["per_g"]["maneuver_point"]`
(`per_g=30` does so at the speed 30 instead of the run case's).
`wake_cores=True` adds the neutral point without
the vortex cores of a wing's wake where they reach the tail: how far a finer mesh can
still move it. `trefftz_slopes=True`, for a half wing above the ground, adds the right
slopes of `CDff` and `e`, which AVL's listing has wrong there. `axes="body"` gives AVL's body axis listing (SB) and
`axes="mixed"` stability axis forces with body axis moments (SM).
`setup.derivatives(alpha=0.05, beta=0.0, ...)` returns the same dict
at a state of your own (`evaluate`'s keywords, or `**setup.trim()["state"]`),
without a trim; `polars=FILE` solves it with section polars.
`setup.derivatives_batch(states)` takes `evaluate_batch`'s list of states and
returns their dicts, solved in parallel: a stability table over many angles.
With `columns=["CLa", "Cma", "CL_d(elevator)"]` it returns numpy arrays
instead, one per name with a number per state, and so does
`evaluate_batch(states, columns=["CL", "CD"])`. Both also take the states as
one dict of arrays, such as `{"alpha": alphas, "delcon": rows}` with a row of
`delcon` or `wrot` per state; a number, or one row, holds for every state.
`volar.solve("plane.avl", 1)` solves run case 1 as `volar solve
--json` does and returns the same dict: `["totals"]["CL"]`,
`["state"]["alpha"]` (degrees), each control's `deflection`, and the
surfaces with their strips. `elements=True` adds each vortex's Delta Cp, and
`elements="gamma,force"` its circulation and force too.
`elements="normalwash"` splits the flow through each control point by its
source, and `["downwash"]` is how much of a tail's downwash the wing makes,
how much the fuselage and so on, in degrees:
`pandas.DataFrame(volar.solve("bd.avl", elements="normalwash")["downwash"])`
is the table that `volar solve --elements=normalwash` prints.
`elements="pressure"` gives each strip the pressure coefficients on the lower
and the upper side of its panels, those of `volar.pressures` (`"NaN"` for a
panel without one, which `float` reads).
`alpha=5`, `beta=2` (degrees), `mach=0.3` and `controls={"elevator": -2}`
set those directly instead of the run case's values, in
`derivatives`, `hinge_moments`, `shear`, `loads` and `solve_table` too, and
`designs={"twist": 1.5}` sets design variables (the model's `DESIGN` lines),
in `survey`, `pressures` and `grid` as well.
`cl=0.6` finds the angle of attack for that lift coefficient,
`velocity=40` trims the case for level flight at that speed (in the .mass
file's units), `load_factor=2` for a pull-up at 2 g and `cm_zero="elevator"`
(also `roll_zero` and `yaw_zero`, a name or a list) finds the deflection with no pitching moment, as `volar
trim`'s options do: `volar.solve("plane.avl", cl=0.6, cm_zero="elevator")`.
`cg=0.2` puts the center of gravity at that x (in the `.avl` file's lengths)
and trims there, with those targets or the run case's own.
In `solve` and `derivatives`, `static_margin=10` finds the place where the
trimmed case has that margin, in percent of Cref, and trims there:
`volar.solve("plane.avl", static_margin=10)["reference"]["xyz"][0]`.
The others go with `solve`, `solve_table`, `derivatives`, `hinge_moments`, `shear`,
`loads`, `survey`, `pressures` and `grid`, whose states start from the trimmed
case.
`polars="test.polars"` solves with a side file's section polars in
all of them, as the program's `--polars` does: a case's dict then has
`clamped` (the strips read past a table's edge, which a `UserWarning` names
too), `re_range`, the strips' smallest and largest Reynolds number,
`re_range_at`, the strip, surface and sections whose tables those two read,
and `swept`, true when the side file's `swept` line turned simple
sweep theory on. `karman_tsien=True` reads the side file's tables as
measured at Mach 0, with the Karman-Tsien rule at the case's Mach number, as
`--karman-tsien` does, and lists the strips past their critical Mach number
(`critical_mach_strips`) and near it (`near_critical_strips`), with the
technology factor `kappa=` (0.87); a `UserWarning` names them. So does one
a polar file whose lift or drag can't be an airfoil's, as with its angles in
radians or its drag in counts.
`volar.hinge_moments("plane.avl", 1)` returns run case 1's control
hinge moments as `volar hinge --json` gives them: in `["hinges"]` a dict per
control with its `chinge`, `deflection` (degrees) and `moment` (`None` where
AVL prints no moments, with the density and velocity both 1).
`volar.shear("plane.avl", 1)` returns run case 1's shear force and
bending moment along each surface as `volar shear --json` gives them, the
stations of each dict in `["surfaces"]` as numpy columns `y`, `shear` and
`moment` from the root to the tip; `torsion=True` adds `torsion`,
about the elastic axis at the chord fraction `at=` (0.25).
`volar.loads("plane.avl", 1, q=1.0)` returns the force of every
vortex, strip drag polar and body segment as `volar loads --json` gives them,
in numpy columns: `kind`, `surface_or_body`, `strip_or_segment`, `vortex`
(-1 where the load has none), and `point` and `force` of shape (N, 3).
`polars="test.polars"` solves with a side file's section polars, as
`volar loads --polars` does, and adds `clamped`, `re_range`,
`re_range_at` and `swept` (as `setup.trim`'s);
`couples=True` adds each strip's section moment as a `couple` entry.
`per_strip=True` gives one force and one `moment` per strip instead,
about the strip's quarter-chord point (or the chord fraction `at=`), for a
beam model.
`volar.survey("plane.avl", points, 1)` returns the flow's velocity at
points off the aircraft as `volar survey` gives it, in arrays of the points'
shape: `points` holds x, y, z in its last axis, so `(N, 3)` or a whole plane
`(ny, nz, 3)` for a contour plot. The dict has `velocity` (over the
freestream speed), `speed`, `mach`, `alpha_deg`, `beta_deg`, `cp0` and the
solved `state`.
`volar.pressures("plane.avl", 1)` returns `volar pressures`' numbers
as columns, one entry per vortex element: `surface`, `strip`, `vortex`,
`point_lower`, `point_upper`, `cp_lower` and `cp_upper`, with the `surfaces`'
names. Strips without pressures (NaN, as AVL gives them where a section has
no airfoil of its own) are named in a `UserWarning`.
`volar.strip_polars("test.avl", [0, 4, 8])` returns `volar polars`'
table as numpy columns: each strip's Reynolds and Mach number, cl, cd and cm
at each alpha (degrees), solved with the section polars of the side file
beside the .avl file (or `polars=FILE`), and its table's `table_cd` and
`table_cm` (NaN for a strip without a section polar). Strips that read their
table past an edge give a `UserWarning`. A run case that needs trim is trimmed
with the file's own drag; `trim_with_polars=True` trims it with the polars, as
`volar.solve(..., polars=FILE)` does.
`volar.stall_polar("test.avl", range(0, 21, 2), polars="stall.polars")` returns
`volar stall`'s table the same way: at each angle (degrees) the lift
coefficient `CL` of the strips held to their polars, the lattice's own
`CL_lattice`, their profile drag `CDvis`, the pitching moment `Cm`, and how many strips are `stalled`, at the run case's trimmed
controls. `mach=`, `beta=` and `controls={"flap": 10}` replace the run case's,
and `designs={"Des1": 0.5}` sets design variables, for `strip_polars` too.
`trim_with_polars=True` trims the run case with the polars here as well, and
`induced_drag=True` adds the column `CDind`, with `best_glide` and `least_sink` (and `other_drag=`) as above, and `damping=True` `volar stall --damping`'s columns `Clp`, `Cl_d(NAME)`, `Cnp`, `Cn_d(NAME)`, `Clr` and `Cnr`,
`autorotation=True` those of `--autorotation` (`"all"` the faster rates too), and `cm_zero="elevator"` the
column `trim(elevator)` of `--cm-zero elevator`, which holds `Cm` at zero, and
with its stops, `cm_zero=("elevator", -25, 15)`, the program's `stops`;
`cg=0.2` moves the center of gravity there, and `extend_polars=True` carries the
polars on to 90 degrees, as `--extend-polars` does; `made_up` then counts the
strips past their own polar's end. `refine=True` finds the largest lift between
the angles, as `--refine` does (`refined`), so that it no longer depends on their
step, and with stops the largest one between them (`refined` in `stops`);
`refined_least` is the least lift of a wing that stalls upside down, or None.
`at_cl=0.8` finds the angle that carries this lift (`at_CL`), as `--at-cl` does,
and `at_cl=[0.4, 0.6, 0.8]` a list with that of each. `at_speed=30` (or a list)
does so for the lift of level flight at that speed, as `--at-speed` does, from
the run case's or the mass file's mass, gravity and density (`at_speed`, with
the `speed` in it).
With several deflections of one control, `controls={"flap": [0, 10, 20]}`, each
row is a deflection: the largest lift `CLmax` and its angle `alpha_CLmax`, the
angle `alpha_stall` where stall starts and the `strip` it starts on, as `volar
stall --control flap=0,10,20` writes them, with `refine=True` also `refined` and
`alpha_refined`, with the stops of `cm_zero` `CLmax_stops` and
`alpha_CLmax_stops`, and with both `refined_stops` and `alpha_refined_stops`; where the lift climbs again far past
the stall, `first_peak` and `alpha_first_peak` are the peak at the stall itself.
A `UserWarning` says when strips turned by a flap without a flap table in the side
file stall by then: that `CLmax` isn't the flapped wing's.
Where a row's wing stalls upside down, `CLmin` and `alpha_CLmin` are its least lift,
and `refined_least` and `alpha_refined_least` with `refine=True`. `each=True` adds the
list `each` with every angle of each row, the dict of one call for it, to draw the
curves side by side; `damping`, `autorotation`, `speed_polar`, `at_cl` and `at_speed` need it here.

A wing that drops past stall can have more than one steady roll rate at an
angle. This lists all of them, to plot over the angle of attack:

```python
curve = volar.stall_polar("wing.avl", range(10, 31), autorotation="all")
rates = []  # (alpha, p'b/2V), NaN at an angle where every roll dies out
for side in ["right", "left"]:
    columns = [curve[c] for c in ["alpha", f"p'b/2V_{side}", f"faster_{side}"]]
    for alpha, first, faster in zip(*columns):
        rates.append((alpha, first))
        rates.extend((alpha, settles) for past, settles in faster)
# import matplotlib.pyplot as plt; plt.plot(*zip(*rates), "o")
```
How well a glider flies with each flap setting, to draw the glide ratio over the
speed, each angle with the section polars at its own flying speed:

```python
table = volar.stall_polar(
    "glider.avl", range(-4, 11), controls={"elevator": 0, "flap": [0, 2]},
    induced_drag=True, own_speed=True, speed_polar=True, each=True,
)
glides = {}  # per flap setting: the speeds and the glide ratio at each
for flap, curve in zip(table["flap"], table["each"]):
    glides[flap] = curve["speed"], curve["CL"] / (curve["CDvis"] + curve["CDind"])
# for flap, (speed, ratio) in glides.items(): plt.plot(speed, ratio, label=f"{flap:g} deg")
```

`table["best_glide"]` has the best ratio of each setting.
With several places, `cg=[0.2, 0.35,
0.5]`, each row is a place, under `X_cg`.
`Prepared.stall`, above, also gives each strip's numbers.
`derivatives`, `solve`, `hinge_moments`, `shear`, `loads`, `survey` and
`pressures` take several run
cases as `modes` does: `volar.solve("bd.avl", [1, 3])` returns those
cases' dicts in a list, and `volar.solve("bd.avl", None)` every run case's.
`volar.solve("b737.avl", mach=0.78, critical_mach=True, kappa=0.95)`
adds each strip's critical Mach number `mcr` from Korn's equation, and lists
the strips past it, as `volar solve --critical-mach` does.
`volar.solve("b737.avl", mach=0.78, polars="b737.polars", wave_drag=0.87)`
adds Lock's wave drag to the strips' drag and gives its share of `CD` as
`cdw`. Every function that takes `karman_tsien=` but `stall` and
`stall_polar` takes `wave_drag=` too; `volar.strip_polars` has a column `cdw`
beside `mcr`, and `volar.solve_table` one per case. With `polars=` each
strip of `volar.solve` also says where its drag comes from: `drag_source` is
`"polar"`, `"cdcl"` (its own `CDCL` line in the file) or `None`.
`volar.solve("bd.avl", convergence=True)` solves the case again on a
mesh of twice the counts and adds how far `CL` and `CDind` are from an
endlessly fine mesh, as `volar solve --convergence` does, with `polars=` too.
`trim_convergence=True` trims the case again there, to the same targets, and
adds how far its angles, rates and deflections are, as
`volar trim --trim-convergence` does.
`volar.solve("b737.avl", controls={"flap": 10}, whole_angles=True)` solves its
state once more with the controls turned by their whole angles, where AVL takes
a deflection as a straight-line change (5 % less lift from that flap), and adds
`whole_angles`, with the keys of `totals`. `whole_angle_trim=True` trims the
case again that way and adds the `state`, `controls` and `totals` it finds, as
`volar trim --whole-angles` does. With `polars=` both take them.
`volar.solve("b737.avl", alpha=8, polars="b737.polars", decamber=True)` adds
`decambered`: the strips past their polar's largest lift, the `margin` in
degrees of the others, and the lift, drag and moment of the stalled wing, as
`volar solve --decamber` does. A polar that ends before a strip's angle is an
error there; `extend_polars=True` carries it on to 90 degrees, and `made_up`
names the strips that see such an angle.
`volar.solve_table("bd.avl")` returns the run cases as one table for
pandas, a row per case: numpy columns `case`, `alpha`, `Mach`, `CL`, `CD` and
the rest of `solve`'s `state` and `totals`, and `deflection(elevator)` for
each control.
`volar.compare(new, old)` gives every number of two results beside each
other with its change, as `volar compare --json` does: `new` and `old` are
what `volar.solve` returned for two versions of an airplane, or the paths of
`volar solve --json` files. `volar.compare(new, old)["totals"]["CD"]` is a
dict of `first`, `second` and `change`; surfaces go together by name, and
`strips=True` adds their strips. `volar.compare_tables(new, old)` does it for
two tables of `volar.grid` or `volar.sweep` at the same inputs (their dicts
or CSV files): each output's largest change and the row it is in.
`volar.grid("plane.avl", {"alpha": [0, 2, 4], "elevator": [-2, 2]})`
solves every combination of those values (angles in degrees, the
first name changing slowest; a design variable's name goes too, as in
`{"twist": [-2, 0, 2]}`) and returns `volar grid`'s table as numpy columns, as `volar.sweep` does: the states (`alpha` and `beta` in radians),
`CL`, `CD` and the other outputs, and `error`. `case=` picks the run case the
rest is taken from; `derivatives=True`, `printed_moments=True`,
`critical_mach=True` (with `kappa=`) and `fast=True` are the program's
options, `polars="test.polars"` solves each state with a side
file's section polars (with `karman_tsien=True` and `wave_drag=0.87` as the
program's options), and `states="table.csv"` solves the states of a table `volar grid`
wrote instead; `progress=callable` is `volar.sweep`'s. When a control or a
design variable varies and `alpha` does not, a warning says that every state
keeps the case's one trimmed `alpha`; `volar.sweep` trims each state.
`volar.sensitivities("sweep.toml", "all", sort="CD", top=5)` returns
the dict `volar sweep FILE --sensitivities PATH,... --json` prints: how the
outputs of the sweep file's base run case change with model paths (one, a
list, `"all"`, or `"shape"` for those that change the airplane's shape),
each derivative with an error bound ([docs/sweep.md](https://github.com/KAISHI0424/VOLAR/blob/main/docs/sweep.md#sensitivities), "Sensitivities"). `tol`, `columns`, `sort` and `top` are the options of
those names, and `fast=False` is `--exact`. `doubled=True` adds to each path
`doubled`, the same numbers at twice the model's vortex counts: where the two
differ much, they are the mesh's more than the airplane's, and `mesh_decides`
counts them (of `numbers`, `signs` change sign, `apart` more move by over a
tenth).
For example, the plane sample's short period with its MIL-F-8785C level:

```python
case = volar.modes("plane.avl", 1, levels="A,I")
sp = next(m for m in case["modes"] if m["name"] == "short_period")
sp["damping_ratio"], sp["level"], sp["level_words"]  # (0.7233..., "one", "satisfactory")
```

`volar.check("vanilla.avl")` returns `volar check --json`'s object for a model
(`status`, `warnings`, the counts and AVL's `summary`) without raising for a
refused file. `wake_cores` is there when a tail lies inside the vortex cores of
the wing's wake, where the downwash depends on the mesh. Each item names the two
surfaces (`upstream`, `downstream`) and the numbers of the `CORE` line that
keeps them apart (`core`). `split_wings` names surfaces that meet at their ends, such
as a wing's panels, but have different `COMPONENT` numbers, which costs lift at the
joint, and the number that joins them (`component`), and `uneven_joints` those whose
strips differ by more than three times in width there (`widths`), with
the number of strips that evens them (`strips`). `run` tells of the `.run` file beside the model,
such as a run case without an `X_cg` line, which flies about x = 0 (`left_out`),
or one with a mass but without the air's density, which the modes need too, or
without a mass although there is a `.mass` file (`not_for_modes`), or whose
moments of inertia no solid body has (`odd_inertias`), or whose center of gravity
lies far outside the airplane (`far_centers`), or whose masses are no longer the
`.mass` file's (`other_mass`).
A warning about a missing airfoil or body file has `likely` where the file is there
in another folder: its name from the model's folder, such as `foils/sd7037.dat`.

Apart from `split_wings` and a doubtful `Sref` or `Bref` (`reference_doubts`), which
are UserWarnings when a model is loaded, the
functions that solve don't repeat what it says of the file: a line AVL
ignores, or a surface that has no vortex elements (`Nchordwise` below 1) and so
loads of 0. Check a model once before a loop over it:

```python
check = volar.check("vanilla.avl")
for w in check["warnings"]:
    print(f"line {w['line']}: {w['message']}")
if "empty_surfaces" in check:
    print("no loads on", ", ".join(check["empty_surfaces"]))
```

`volar.mass("supra.mass")` returns `volar mass --json`'s object: the total
`mass`, the center of gravity `cg` and the `inertia` about it, in the units the
file names (`units`, `derived_units`). `apparent=True` adds the mass and inertia
of the air that moves with the wings (`apparent`, with each surface's share),
which VOLAR and AVL add to the airplane's own for the modes:

```python
m = volar.mass("supra.mass", apparent=True)
unit = m["units"]["mass"]["name"]
print(m["mass"], unit, m["cg"], m["inertia"]["iyy"])
print("air moving up and down with the wings:", m["apparent"]["mass"]["mzz"], unit)
```

`volar.check_sweep("sweep.toml")` returns `volar check --json`'s object for
a sweep file (`status`, `points`, `error`, `mach_warnings`, `dropped_trims`,
and `levels` when the sweep has `hq_category` and `hq_class`) without raising
for a refused one.

A sweep's mode columns take the rate terms with `rate_terms = true` in
`[output]`. When every surface of the model shares one `COMPONENT` they find no
wake lag and change nothing; `volar.sweep_points` and `volar.check_sweep` then
have `no_wake_lag`: `component`, `surfaces`, the note as `message` and
the `lag_pairs` to put in the sweep file:

```python
check = volar.check_sweep("lag.sweep.toml")  # b737.avl, rate_terms = true
if "no_wake_lag" in check:
    pairs = [":".join(p) for p in check["no_wake_lag"]["lag_pairs"]]  # ["Wing:Stab", "Wing:Fin"]
    print("lag_pairs =", pairs)
```

With pandas installed, `summary=True` also turns an `sp_level`,
`dutch_roll_level`, `phugoid_level`, `roll_level`, `spiral_level` or `roll_spiral_level` column into an ordered categorical of the levels 1 to 4, and
`volar.LEVELS` names them (`volar.REQUIREMENTS` names the
MIL-F-8785C paragraph and table each mode's level is judged by):

```python
import pandas as pd
columns, summary = volar.sweep("hq.sweep.toml", summary=True)  # columns: CL, sp_level
counts = pd.DataFrame(columns)["sp_level"].value_counts(sort=False)
named = {volar.LEVELS[int(k)]: n for k, n in counts.items()}  # {"satisfactory": 0, ...}
```

A point whose `Mach` value lies outside 0 <= Mach < 1 fails, so
`volar.sweep`, `volar.sweep_csv` and `volar.sweep_points` warn of it first
with a `UserWarning` (`point N: Mach ... is outside the subsonic range
...`), as `volar sweep` prints it. To silence them:

```python
import warnings
with warnings.catch_warnings():
    warnings.simplefilter("ignore", UserWarning)
    columns = volar.sweep("mach.sweep.toml")  # Mach = [0.5, 1.2]: row 2 fails
```

Sweeping a variable that the base run case trims drops that trim: the
sweep sets it directly at each point. `volar.sweep_points` and
`volar.check_sweep` list such variables in `dropped_trims`, with the note
`volar sweep` prints. plane.run's case 1 trims alpha to a lift
coefficient, so an alpha sweep over it drops that trim:

```python
import volar
points = volar.sweep_points("alpha.sweep.toml")  # alpha = [0, 2, 4], case 1
for d in points["dropped_trims"]:
    print(d["path"], "-", d["message"])
# alpha - Run case 1 trims alpha; at each point the sweep sets alpha directly instead, so that trim is dropped.
```

Both have `left_out` (`line` and `message`) when the base run case has no line
for a value that the `.avl` file gives, such as `X_cg`: AVL takes 0 there. Both
have `case_notes`, a list of the same, when that case's center of gravity lies
far outside the airplane, or when no solid body has its moments of inertia and the
sweep asks for modes. Both have `split_wings`, as `volar.check` has it, when surfaces
of the model that meet have different `COMPONENT` numbers, and `reference_doubts`, when
its `Sref` or `Bref` belongs to half the wing or to other units; `volar.sweep` and
`sweep_csv` warn of both. Both have `idle_fast`, a sentence, when the sweep file's `fast = true` changes
nothing, because every point is trimmed and there are no sensitivities. And both
have `extended_polars` (`above`, `below` and `left`) when the file has
`extend_polars = true`: the angles in degrees past which its section polars are
made up, and how many polars stay as they are, and `no_flap_table` (`controls`
and `note`) when it asks for a stall column and turns a flap by a degree or more
that the side file has no flap table for (the sweeps also warn afterwards of rows
whose stall columns are NaN, and why), and `polar_warnings`, a list of
sentences, when a section polar's lift or drag can't be an airfoil's or the polars
roll and yaw a symmetric airplane.

`outputs`' moments are in geometry axes, as `volar grid` writes them (AVL's
listings and `volar solve --json` print Cl and Cn with the opposite sign,
in its standard axes). A sweep file's `[output]` `columns` (and `volar grid
--printed-moments`) take those printed values too: `volar.PRINTED_MOMENTS`
(`Cl_std`, `Cl_stab`, `Cn_std`, `Cn_stab`) are `volar solve --json`'s `Cl`,
`Cl'`, `Cn` and `Cn'` (`_std` in body axes, `_stab` in stability axes). Angles are radians, `wrot` is the rotation rate in geometry axes per
unit speed and length (AVL's WROT), `delcon` the control deflections in
degrees. `evaluate` and `evaluate_batch` (parallel over the states) give
the `volar` program's exact solves bit for bit; `fast=True` gives `volar
grid --fast`'s (equal to round-off).

Build and test from the repository (needs Rust and Python 3.9 or later):

```
pip install maturin pytest
cd python/volar-py
maturin develop --release
cargo build --release -p volar-cli --manifest-path ../../Cargo.toml
pytest tests
```

The tests compare every state of `volar grid` tables (plane, supra, bd,
b737) with the module's values bit for bit, and each strip's arrays with
`volar solve --json`'s. This folder is its own Cargo
workspace, so the root workspace's build and tests need no Python. CI
(`.github/workflows/python.yml`) builds the wheel on Linux, Windows
and macOS, installs it and runs these tests against the `volar` program of
the same commit; the wheels are kept as the run's artifacts.

The wheel ships type stubs (`volar.pyi` as `volar/__init__.pyi`, with a PEP
561 `py.typed` marker), so editors and `mypy --strict` know every
function's arguments and the shapes of the dicts it returns: `volar.modes`
gives typed case dicts whose option keys (`level`, `condition`,
`mass_sensitivities`) are optional, as in `docs/schema/modes.schema.json`.
CI also checks that `mypy` rejects wrong uses of them
(`tests/typing/wrong.py`).
