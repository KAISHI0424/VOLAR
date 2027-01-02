# What is new in volar (Python)

## 0.0.3

New functions:

- `volar.mass`: a mass file's total mass, center of gravity and inertia, and
  with `apparent=True` the mass of the air that moves with the wings. `not_set`
  names a gravity or an air density that the file leaves out, which AVL takes as 1,
  and `odd_inertias` the rows with moments of inertia that no solid body has;
  `volar.modes`, `locus`, `response` and the frequency functions warn of such a run case, and
  of one whose center of gravity lies far outside the airplane.
- `volar.compare_tables`: two tables of `volar.grid` or `volar.sweep` beside
  each other, each output with its largest change.
- `volar.response`: the time history after a control step, a doublet or a
  gust, as numpy columns; `damper=("rudder", "r", -20)` puts a damper to work
  (`washout=T` with a washout filter, `servo=S` with a control that lags behind), to compare a gust with it and without.
- `volar.frequency_response`: each state's gain and phase to a control or a
  gust over a list of frequencies.
- `volar.frequency_summary`: each state's largest gain, where it is, and the
  bandwidth.
- `volar.loop_margins`: the gain and phase margins of a pitch or yaw damper,
  and whether the airplane is stable with it; `washout=T` puts a washout filter
  of T seconds into the loop, which lets the yaw rate of a steady turn through,
  and `servo=S` the lag of the control.
- `volar.locus`: the root locus over the flight speed, the mass, the center of
  gravity (`cg=`, trimmed again at each place) or a damper's gain, a complex column per mode, and each one's name; `trim_each=True` trims
  every speed again with section polars, `crossings=True` finds where a mode
  turns unstable or stable, such as the most aft center of gravity, and
  `meetings`, where an oscillation parts into two real modes or two join, `levels="B,I"` gives each mode's
  MIL-F-8785C level along the sweep, with both `level_changes` where a mode
  changes it, `washout=T` puts a damper's washout filter and `servo=S` its control's lag into the loop, and `eig=PATH` also writes AVL's eigenvalue file.
- `volar.write_eig`: the eigenvalues of answers of `volar.modes`, such as a
  loop over CG places, as AVL's eigenvalue file.
- `volar.sweep_models`: each geometry of a sweep's points as an `.avl` file
  that AVL opens, with the files it needs.
- `volar.track_modes`: which mode of each answer of `volar.modes` goes on from
  which, over a range of speeds or CG places.

New options:

- `volar.solve(convergence=True)` goes with `polars=`.
- `volar.solve(trim_convergence=True)`: how far a trim's own angles, rates and
  deflections are from an endlessly fine mesh's.
- `volar.stall_polar` and `Prepared.stall`: `induced_drag=True` gives the induced
  drag of the strips' lift, `CDind`. `Prepared.stall` then also says at which
  angle the glide is best, `best_glide`, and with `refine=True` where it is
  between the angles given (`refined` in it). Its `other_drag=CD` counts the drag of
  what has no strips, such as a fuselage; without it `left_out_CDo` in the dict is
  the run case's `CDo`, where that is not zero. With a mass, a gravity and a
  density `best_glide` also has its `speed` and the rate `sink` at which the
  airplane loses height, and `least_sink` is the glide that loses it the most slowly;
  `refine=True` finds that one too between the angles given, and
  `speed_polar=True` gives both at every angle, the arrays `speed` and `sink`.
  `volar.stall_polar` has all of these too, with `other_drag=`, and the two glides
  over several deflections or places of the center of gravity as columns, so one
  call says which flap setting glides best.
- `volar.stall_polar(..., each=True)`: with several deflections of a control or
  places of the center of gravity the list `each` has every angle of each one, and
  `damping`, `autorotation`, `speed_polar`, `at_cl` and `at_speed` are allowed, with the
  warnings of each curve.
- `volar.stall_polar` and `Prepared.stall`: `own_speed=True` reads the polars of each
  angle at the Reynolds and Mach numbers of the speed that the airplane flies at
  there, not at the run case's, and gives these speeds as the array `own_speed`. Without it a
  warning names it where the best glide is flown far from the run case's velocity.
- `volar.stall_polar` and `Prepared.stall`: `at_cl=0.8` finds the angle that
  carries this lift, with the drag and the moment there (`at_CL`); a list of
  lifts gives a list. `volar.stall_polar(..., at_speed=30)` does so for the lift
  of level flight at that speed.
- `volar.solve(decamber=True)` has the same `CDind` in `decambered`, and the
  pitching moment `Cm` of `Prepared.stall`.
- `Prepared.stall(deflections={"flap": [0, 10, 20]})` gives a curve for each of
  several deflections of one control, solved side by side, and
  `xyz_ref=[[0.2, 0, 0], [0.4, 0, 0]]` one for each of several places of the
  center of gravity.
- `volar.stall_polar` and `Prepared.stall`: `damping=True` also gives the yawing
  moment of a roll, `Cnp`, and of each control, `Cn_d(NAME)`, and the moments of
  a yaw rate, `Clr` and `Cnr`, past stall. `Prepared.stall` then says in
  `roll_reversals` (and in `roll_reversals_down` for a wing that stalls upside
  down) from which angles on a roll drives itself and each control rolls the
  other way than below stall.
- `cl=`, `velocity=`, `cm_zero=`, `roll_zero=` and `yaw_zero=`: `volar
  trim`'s targets, in `volar.solve`, `volar.solve_table`, `volar.derivatives`,
  `volar.hinge_moments`, `volar.shear`, `volar.loads`, `volar.survey`,
  `volar.pressures` and `volar.grid`.
- `load_factor=2` in the same functions: trimmed for a pull-up with the lift at
  twice the weight, as `volar trim --load-factor` does.
- `cg=` in the functions of the two lines above and in `volar.modes`: the center of
  gravity somewhere else, trimmed again there, without editing the `.run` file.
- `volar.sweep` and the other sweep functions: `load_factor = 2.5` in a sweep file's
  `[sweep]` flies every point in such a pull-up; `volar.check_sweep` and
  `volar.sweep_points` have it in `uses`.
- `volar.solve` and `volar.derivatives`: `static_margin=10` puts the center of
  gravity where the trimmed case has that static margin, in percent of Cref.
- `trailing_legs=`, `profile_drag=` and `body_velocity=`: the force options of
  AVL's OPER menu, in `Model.prepare`, in the functions of the line above and
  in `volar.modes`, `volar.response`, `volar.frequency_response`,
  `volar.frequency_summary`, `volar.loop_margins` and `volar.locus`.
- `volar.sweep`: with `polars` in the sweep file its `[output]` columns
  `stall_margin` and `stalled_strips` tell how far each point is from stall.
  `extend_polars = true` beside `polars` carries polars that end past stall on to
  90 degrees for them, and `made_up_strips` counts the strips out there.
- `volar.solve`: `decamber=True` with `polars=` gives the stalled strips and the
  margin of the others (`decambered`), with `whole_angles=True` also for the
  controls turned that way (`whole_angles_decambered`); at a trimmed state too.
  `extend_polars=True` carries polars that end past stall on to 90 degrees for it.
- `volar.solve`: `whole_angles=True` compares with controls turned by their
  whole angles, `whole_angle_trim=True` trims with them (both with `polars=`
  too), and
  `elements="normalwash"` shows what a tail's downwash comes from, strip by
  strip and as the rows of a table in `downwash`; `volar.compare` puts two
  runs' tables side by side. `elements="pressure"` gives the pressures of
  `volar.pressures` strip by strip.
- `volar.derivatives`: `by_surface=True` splits every derivative into what each
  surface and body adds, `per_g=True` gives how far each control turns for one g more in
  a pull-up and the maneuver point (`per_g=30` at the speed 30), `wake_cores=True` gives the neutral point without the
  vortex cores of a wake that reach a tail, `trefftz_slopes=True` the right slopes of
  `CDff` and `e` with both symmetry planes on, and every answer has the
  `static_margin`.
- `volar.stall_polar` and `Prepared.stall`: `autorotation=True` gives the
  steady roll rate that a dropped wing settles at past stall, with the yawing
  moment there (`Cn_right`, `Cn_left`), and the second the angle from which on there is one (`autorotation_from`);
  `autorotation="all"` also the faster rates after a harder push
  (`faster_right`, `faster_left`) and their yawing moments
  (`faster_Cn_right`, `faster_Cn_left`).
- `volar.stall_polar` and `Prepared.stall`: `cm_zero="elevator"` holds the
  pitching moment at zero at every angle and gives the control's deflections
  (and a UserWarning where it can't: the angles between which it does),
  and with its stops, `cm_zero=("elevator", -25, 15)`, the largest lift that it
  holds between them (`stops`, and in the tables over deflections and places
  `CLmax_stops`);
  `cg=` of `volar.stall_polar` puts the center of gravity at another x, and
  a list of places gives a row for each.
- `volar.stall_polar` and `Prepared.stall`: `extend_polars=True` carries polars
  that end past stall on to 90 degrees, for angles past their last row, and
  `made_up` tells the strips that see one. `Prepared.stall` has the `first_peak`
  of a lift that climbs again far past the stall and says in `CLmax_at_end`
  that the largest lift is at an end of the angles given, and the rows of
  `volar.stall_polar` over several deflections or places have it too.
- `volar.stall_polar` and `Prepared.stall` warn when a flap that has no flap
  table in the side file turns strips that stall by the largest lift: `CLmax`
  is then not the flapped wing's.
- `Prepared.stall`: `CLmin` is the least lift of a wing that stalls upside down,
  and `autorotation_down_from` the angle from which on down it keeps rolling;
  `stalled_down` and `onset_down` tell which strips are past their polar's least
  lift, a tail's too, and where that starts (`volar.stall_polar` counts them, and
  its tables over deflections and places have the columns `CLmin` and
  `alpha_CLmin`, with `refine=True` `refined_least` and `alpha_refined_least`).
- `volar.stall_polar` and `Prepared.stall`: `refine=True` finds the largest lift
  between the angles given, in steps of 0.05 degrees (`refined`), the least one of
  a wing that stalls upside down too (`refined_least`), and with the
  stops of `cm_zero` the largest one between them (`refined` in `stops`, in the tables
  `refined_stops`).
- `volar.stall_polar` and `Prepared.stall`: a run case with velocity 0 reads
  each polar at its lowest Reynolds number, with a UserWarning, as `volar stall`
  does.
- `volar.stall_polar`: the pitching moment past stall, and the largest lift at
  each of several deflections of a control
  (`controls={"flap": [0, 10, 20]}`).
- `volar.modes`: how far each derivative, the mass and each inertia can change
  before a mode turns, and which (`margins=`, and `mode` in `cg_margin`), the size and phase of every state in each mode (`shapes=`),
  the textbook's formula for each mode (`closed_forms=`, with
  `closed_form_limits` where the formulas are of little use), each case from a
  session of its own (`fresh=`), and with `rate_terms=` each mode before its
  terms (`without_rate_terms`). Where two oscillations go by one name, `same_name`
  says which is nearest to that name's formula.
- `volar.grid`: a design variable among the `vary` values, such as
  `{"twist": [-2, 0, 2]}`, each state solved from the one setup; its column is
  `g1` for the file's first. A warning says that the states keep the run
  case's one trimmed `alpha`, so that `CL` and the moments change with a control
  or a design variable; a sweep file trims each state.
- `volar.sensitivities`: a large airplane's many dimensions take a quarter of
  the time or less, equal to round-off; `fast=False` solves each exactly, and
  the dict's `fast` says which. `doubled=True` gives each one also at twice the
  vortex counts, which tells the mesh's part from the shape's, and
  `mesh_decides`, how many of the numbers change sign or by over a tenth.
- `volar.sweep_first`: `between=True` finds where `stall_margin` gets to 0 from
  the last two rows before the stall, not on a line across the drop there, and
  a value below 0 on the line from the stall to the row past it.
- `volar.sweep_best`: `between=True` also gives the point between the rows, on
  the parabola through the best one and the two beside it.
- `volar.sweep_summary`, `volar.sweep_best` and `volar.sweep_first`:
  `where="Mach = 0.3"`, or a list of such conditions, keeps only the rows that
  fit, each with its number in the file.
- Section polars: the side file and its tables may also be Latin-1, or start with
  a UTF-8 byte order mark as Excel's "CSV UTF-8" does.
- `volar.check`: `run` has `not_for_modes` when a run case that gives a mass or
  an inertia has no line for something else that the modes need, such as the
  density, or gives neither beside a `.mass` file with masses, `other_mass` when
  no run case has the `.mass` file's mass and inertias, `odd_inertias` when no
  solid body has a case's, and `far_centers` when a case's center of gravity lies
  far outside the airplane.
- `volar.check_sweep` and `volar.sweep_points` have `left_out` when the base run
  case has no line for a value that the `.avl` file gives, such as `X_cg`, and
  `idle_fast` when `fast = true` changes nothing in the sweep.
- They have `case_notes` when that case's center of gravity lies far outside the
  airplane, or its moments of inertia are no solid body's and the sweep has modes.
- `volar.check_sweep` and `volar.sweep_points` have `extended_polars` when the
  sweep file has `extend_polars = true`: the angles past which its section polars
  are made up. `volar.sweep` and `volar.sweep_csv` say it in a UserWarning.
- They have `no_flap_table` when the sweep file asks for a stall column and turns
  a flap that the side file has no flap table for, whose strips then stall as
  the section as drawn does; the two sweeps warn of it too.
- `volar.sweep` and `volar.sweep_csv` warn of rows whose stall columns are NaN, with
  how many there are and why the first has no stall state.
- They have `polar_warnings` when the sweep file's section polars can't be right,
  and the two sweeps warn of those too.
- `volar.check` and `volar.check_sweep` give `likely` with a missing file that is
  there in another folder: the name to write instead.
- `volar.check_sweep` tells every line that a sweep refuses, not only the
  first, and which files, run case and modes it uses.
- Sweep files with section polars take `sensitivities` too, with the profile
  and wave drag in them, and the mesh error columns.
- Sweep files take the center of gravity as parameters: `X_cg`, `Y_cg` and
  `Z_cg` (also in `volar.RUN_CASE_NAMES`).
- Sweep files take every stability derivative as a column (`Cnb`), what a
  surface or body adds to it (`Cnb(Fin)`), a control's power (`Cnd(rudder)`),
  a tail's downwash (`downwash(Stab)`), the `neutral_point` and the
  `static_margin`.
- Sweep files take `per_g(elevator)` as a column, how many degrees a control turns
  for one g more in a pull-up, and the `maneuver_point` and `maneuver_margin`, the
  place of the center of gravity where that is zero.
- Sweep files take `bending(Wing)` and `shear(Wing)` as columns: the largest
  bending moment and shear along a surface's span, as `volar.shear` has them.
- `volar.shear` has `joints` where a wing stands in the file as two surfaces or
  more: what the outer panel hands over, and the loads at the inner one's root
  with it.
- Sweep files take `margin(Cm_q)` as a column: how much of this derivative of
  the modes' system is left where a mode turns unstable as it shrinks.

- `volar.__version__`: the version of the package.

Numbers that change:

- `volar.stall_polar` and `Prepared.stall` read each section's polar at the
  angle of the flow that it meets. Before, they read it at about the tangent of that angle, 0.7 degrees
  too far at 20 degrees and 5 at 40. The lift below stall moves by less than half
  a percent, past a sharp stall by several percent, and deep in a stall states are
  found where there were none.
- The same two, and the stall columns of a sweep, take each section's lift slope
  from the panels that stand for it, not as 2 pi for every section. Before, a
  section whose polar is less steep than that stalled up to a degree or two too early,
  and below stall its lift was a few percent too high.
- A section polar's measured `cm` takes the place of the moment that the
  lattice gives the airfoil's camber line. Before, the camber counted twice.
- `volar.modes` for a model without a `.mass` file has no apparent mass of the
  air, as in AVL. Before, it was added, which moved the modes of a light
  airplane far.
- A sweep over `Xref`, `Yref`, `Zref` or `CDp` gave the same row at every
  point. It moves them now when there is no run file, and raises a
  `ValueError` with the name to sweep when there is one.
- `volar.sensitivities` by the Mach number, `Xref`, `Yref`, `Zref` or `CDp`
  were 0. They are the derivatives now.
- The CSVs of a sweep write a number below 1e-5 as `4.14e-17`, not as
  `0.0000000000000000414`, and one of 1e16 or more as `1e300`, not as a one with
  300 zeros. It is the same number.

- `volar.stall_polar` and `Prepared.stall` try an angle that has no solution from the
  angles before it from the next solved one too, as on a glider with its flap down,
  whose stall curve had holes. Every other angle has the same numbers.
- `volar.solve` with `decamber=True`, and the stall columns of a sweep, have a state
  too where only angles on the way from 0 degrees have none, or where it is reached only
  from an angle up to three degrees further on, as on a glider with its
  flap down; they gave an error or NaN.

Messages:

- `volar.check` names a control that a run file can't set, such as `flap`
  after `yawflap` or `roll`, as `misread_controls`.
- `volar.check`: `polars` has `slope_warnings` when the lift of a polar file
  can't be an airfoil's, as with its angles in radians, and `drag_warnings`
  when its drag can't, as in drag counts.
- Every function with `polars=` gives these warnings as `UserWarning`s, and one
  for polars that roll and yaw a symmetric airplane, as the program prints them.
- `volar.check`: `split_wings` names surfaces that meet at their ends, such as a
  wing's panels, but have different `COMPONENT` numbers, which costs lift at the joint.
  `volar.load` and the functions that load a path warn of it, and so do `volar.sweep`
  and `sweep_csv`; `check_sweep` and `sweep_points` have the same item for a sweep's model.
- `volar.check`: `uneven_joints` names surfaces that meet with strips of very
  different width, which puts the load beside the joint off, with the number of
  strips that evens them.
- `volar.check` names the sections without an airfoil on a surface that has
  cambered ones, where AVL takes a flat plate without a word, as `bare_sections`.
- `volar.check` names a surface in the plane of symmetry that is cambered or set at an
  angle, which pushes the airplane sideways without sideslip, as `turned_fins`.
- `volar.check` names a surface that is on one side only, with no other half across from
  it, as `lone_halves`: a `YDUPLICATE` may be missing.
- `volar.check` says where `Sref` or `Bref` belongs to half the wing, or both to other
  units than the model's, as `reference_doubts`, and where the reference point lies far
  outside the model. `volar.load`, the functions that load a path, `volar.sweep` and
  `sweep_csv` warn of the area and the span; `check_sweep` and `sweep_points` have the
  same item for a sweep's model.
- Where a state past stall has no solution, or a strip's angle or its flap lies
  outside its tables, the message names the strip by its surface and place too:
  `strip 26 (H-stab, y 0.1831)`, and the strip past its polar's end where the steps do
  not settle.
- `Prepared.stall` has `from_alpha`, the angle of the state that each one was solved from.
- `volar.stall_polar`: `best_glide` and `least_sink` have `no_solution`, `"below"`,
  `"above"` or `"both"`, where the next angle on that side has no solution, so that
  the glide may be better there.
- A trim that stops because its control is only on surfaces without vortex
  elements names the control in its `ValueError`, and in a sweep's `error`.
- `volar.pressures` names the strips whose pressures are NaN, and the section
  that needs an airfoil of its own.

## 0.0.2

New functions:

- `volar.solve` and `volar.solve_table`: a run case's forces, moments and
  strips, or several cases as one table. `solve(convergence=True)` compares
  them with a finer mesh.
- `volar.check`: a model file's warnings, counts and notes before solving, such
  as a tail whose downwash depends on the mesh, and its `.run` file's (`run`).
- `volar.compare`: two results of `volar.solve`, such as two versions of an
  airplane's, beside each other with the change of each number.
- `volar.derivatives`: the stability derivatives of a run case.
- `volar.grid`: every combination of angles, rates, controls and Mach
  numbers, or the states of a table.
- `volar.hinge_moments`, `volar.shear` and `volar.loads`: the control
  surfaces' hinge moments, the shear force, bending moment and torsion along
  the span, and the forces on the structure.
- `volar.survey` and `volar.pressures`: the flow's velocity at points off
  the model, and the pressures on the wings' two surfaces.
- `volar.strip_polars`: each strip's section numbers from a side file's
  polars.
- `volar.stall_polar`: the lift curve and the profile drag past stall as a
  table.
- `volar.sensitivities`: the derivatives of a sweep's outputs by its
  parameters, with error bounds.
- `volar.write_csv` and `volar.read_csv`: the columns of `volar.sweep` or
  `volar.grid` as the CSV the programs write, and back.
- `volar.sweep_best` and `volar.sweep_first`: the best row of a sweep's
  results, and the first that passes a value. They and `volar.sweep_summary`
  take a CSV or the columns that `volar.sweep` and `volar.grid` return.
- `Prepared.trim`, `Prepared.derivatives`, `Prepared.derivatives_batch` (many
  states in parallel) and `Prepared.stall`: trimming, the derivatives and the
  lift past stall at a prepared setup.

New options:

- `polars=`, `karman_tsien=` and `kappa=`: section polars and the
  compressibility corrections, in the functions above, `Prepared.evaluate`,
  `Prepared.evaluate_batch`, `Prepared.evaluate_arrays` and `volar.modes`.
- `wave_drag=KAPPA`: Lock's wave drag with section polars, in the functions
  above that take them but the stall ones.
- `damping=True`: the roll damping and the controls' rolling moments past
  stall, in `volar.stall_polar` and `Prepared.stall`.
- `Prepared.evaluate_batch` and `Prepared.derivatives_batch` take their states
  as one dict of arrays too, such as `{"alpha": alphas}`.
- `columns=` in `Prepared.evaluate_batch` and `Prepared.derivatives_batch`: the
  numbers named, each as an array over the states.
- `skip=True`: a list of run cases leaves out those that can't be trimmed, with
  a UserWarning each, in the functions that take several.
- `designs=`: values for the model's design variables, in the functions above
  that solve a run case, in `volar.modes` and in `Model.prepare`;
  `Model.designs` lists their names. `Prepared.evaluate`,
  `Prepared.evaluate_arrays`, `Prepared.derivatives` and the states of the
  batches take them per state: fifty twists of supra in 0.18 s instead of the
  2.2 s of preparing a setup for each.
- `volar.modes`: trim targets (`cl=`, `velocity=`, `cm_zero=`, `roll_zero=`,
  `yaw_zero=`), the wake's lag (`rate_terms=`, `lag=`, `lag_pairs=`), the
  system's matrices (`matrices=`), Etkin's approximate equations of motion
  (`approximate=`), how far aft the CG can go (`cg_margin=`) and the air's
  apparent inertia about the CG (`apparent_about_cg=`).
- Sweep files take section polars: `polars`, `karman_tsien` and `wave_drag`
  in `[sweep]` trim every point with a side file's drag and moments and
  Lock's wave drag.
- `progress=` in `volar.sweep`, `volar.sweep_csv` and `volar.rerun_failed`: a
  function told how far the run is, which can stop it.

## 0.0.1

The first release: `volar.load`, `Model.prepare`, `Prepared.evaluate`,
`Prepared.evaluate_batch`, `Prepared.evaluate_arrays`, `volar.modes`,
`volar.sweep`, `volar.sweep_csv`, `volar.sweep_points`,
`volar.sweep_summary`, `volar.check_sweep`, `volar.failed_parameters` and
`volar.rerun_failed`.
