# Parametric sweeps

VOLAR solves many states of one geometry quickly (improvement plan Wave
B). This page shows the library path and `volar grid`, its command line
(below); a sweep file comes later.

## The pieces

- `Prepared::new` builds what does not depend on the state once: the
  influence matrix, its LU factors, the unit solutions, the velocity
  matrices. On b737 that is most of a 0.5 s solve.
- `Prepared::solve` gives AVL's numbers bit for bit at any state of the
  same Mach number and reference point (about 21 ms on b737);
  `Prepared::solve_fast` uses the unit solutions' velocities (about 1 ms,
  equal to round-off); `Prepared::solve_batch` runs `solve_fast` over many
  states in parallel.
- `volar_aero::sweep::row` turns a state and its result into a `SweepRow`
  (inputs, then the `OUTPUTS` columns: CL, CD, CY, Cl, Cm, Cn, CLff,
  CDff, CYff, e); `volar_aero::sweep::row_with_derivatives` adds the
  `DERIVATIVES` columns (CLa, CYb, Clp, Cmq, Cnr, Cma, as `ST` prints them,
  from `volar_aero::sweep::derivative_values`).
- `volar_aero::sweep::table_csv` writes the rows as CSV (`header` or
  `header_with`, one line per state, numbers that read back to the same
  bits, a failed state with empty outputs and its error text) and
  `volar_aero::sweep::read_table_csv` reads it back (`TableError`).
- A row may carry its Mach number (`SweepRow::mach`): when every row
  does, the table has a `mach` column after `wz` (`header_full`), and
  `read_table_csv` reads tables with or without it (`sweep_mach.rs`).
- A row may carry the roll and yaw moments as AVL prints them
  (`SweepRow::printed_moments`, from `volar_aero::sweep::printed_moments`,
  T2596): when every solved row does, the table has the `PRINTED_MOMENTS`
  columns before `error` (`header_printed`). In the same way a table can count
  the strips past their critical Mach number at each state (`SweepRow::past_mcr`,
  T2678) in a last column before `error` (`PAST_MCR`, `header_critical`).
- `volar_aero::sweep::grid` builds a full-factorial set of states from a
  base state and `SweepAxis` lists (a `SweepVariable`: alpha, beta, a
  rate component or a control by name; the first axis changes slowest;
  `GridError` for an unknown control). `volar_aero::sweep::grid_designs`
  does it with design variables among the axes (`SweepVariable::Design`,
  T3379), and gives each state its own design changes with it; a table's rows
  carry them in columns `gK`, `K` the variable's number in the `.avl` file
  (`SweepRow::designs`).
- `volar_aero::sweep::solve_grid` solves any set of states, so `Mach` and
  `Xref` axes work too. It factors once per Mach number and takes that setup to
  each reference point: `Prepared::about` on the exact path (T3632, bit for bit
  a fresh setup), `Prepared::moved_to` on the fast one.
- `volar_aero::listings::batch_mrf` writes one of AVL's MRF files per
  state, and `Prepared::loads` gives each state's element loads
  (`docs/loads.md`).

## Example

```rust
use volar_aero::sweep::{read_table_csv, row_with_derivatives, table_csv};
use volar_aero::{AxisOptions, OperatingPoint, Prepared, references, solve};
use volar_geom::{Vec3, mesh::Mesh};

let dir = volar_testdata::runs_dir();
let path = dir.join("plane.avl");
let case = volar_io::case::load(&path).unwrap();
let latin1 = volar_io::text::decode(&std::fs::read(&path).unwrap()).latin1;
let mesh = Mesh::from_avl(&case.avl, &dir, latin1).unwrap();
let h = &case.avl.header;
let prep = Prepared::new(&case.avl, &mesh, h.mach, h.xyz_ref, h.xyz_ref).unwrap();

// Alpha from -4 to 10 degrees.
let points: Vec<OperatingPoint> = (-4..=10)
    .map(|deg| OperatingPoint {
        alpha: f64::from(deg).to_radians(),
        beta: 0.0,
        wrot: Vec3::new(0.0, 0.0, 0.0),
        delcon: vec![0.0; mesh.n_controls],
        mach: h.mach,
        xyz_ref: h.xyz_ref,
        cdref: h.cdp_used(),
    })
    .collect();
let sols = prep.solve_batch(&case.avl, &mesh, &points, &[]);
let refs = references(h);
let rows: Vec<_> = points
    .iter()
    .zip(&sols)
    .map(|(p, s)| row_with_derivatives(p, s, refs, AxisOptions::default()))
    .collect();
let csv = table_csv(&rows).unwrap();
println!("{csv}");

// Each row's CL is a single solve's, to round-off.
let back = read_table_csv(&csv).unwrap();
for (p, r) in points.iter().zip(&back) {
    let cl = r.result.as_ref().unwrap()[0];
    let single = solve(&case.avl, &mesh, p, &[]).unwrap().totals.loads.cl;
    assert!((cl - single).abs() <= 1e-12 * single.abs().max(1.0));
    // CLa of a wing below stall.
    assert!(r.derivatives.unwrap()[0] > 1.0);
}
```

## Sweep files

A sweep file (TOML, described in docs/sweep.md) lists parameters by name.
`bind_points` sets each point's values on a base run case
(`volar_aero::exec::CaseValues`) by the names of `RUN_CASE_NAMES`
(`alpha`, `beta` in degrees, `pb2V`, `qc2V`, `rb2V`, `Mach`, `CDo`, `X_cg`, `Y_cg`, `Z_cg`), then
the file's control and design names; any other name gives a `BindError`
with the parameter's line. `sweep_file_csv` solves the bound points
(as `solve_grid` does, design changes sharing the setups: T1280, `sweep_design_count.rs`) and writes one row per
point: the parameters' values, the `[output]` columns (any of `OUTPUTS`
and `DERIVATIVES`, `OUTPUTS` when none are given) and `error`; an unknown
column gives a `SweepFileError`, and `column_refusals` (T3256) lists every one. `PRINTED_MOMENTS` (T2595: `Cl_std`,
`Cl_stab`, `Cn_std`, `Cn_stab`) are the roll and yaw moments as AVL's `FT`
listing prints them, since `OUTPUTS`' `Cl` and `Cn` are about the
geometry's axes; `printed_moments` gives them for a solved state
(volar-cli's `sweep_printed_moments` test).
`input_columns` names the columns before the outputs (the parameters', then
the `[[derived]]` paths; T1602) and `input_values` gives their values at a
point (`sweep_derived.rs`).

`run_sweep_file` does it all from the sweep file's path: it loads the
`model` with its `mass` and `run` files (relative to the sweep file's
folder; the `.avl` file's companions when not named), takes run case
`case` (or 1) as the base (`volar_aero::exec::case_values`) and returns
`sweep_file_csv_models_with`'s text: `sweep_file_csv`'s, and with model
paths (`WING.section2.chord`, `Sref`, ...; docs/sweep.md) the geometry
swept too, one mesh per geometry group, the groups in parallel, each row
equal to the edited file's own sweep bit for bit (`sweep_geometry.rs`).
The groups' setups at each Mach number form a chain
instead (T1606, T1609, T1610; not when sensitivities are asked for, nor when
the chains would save less than half the setups), each moved from the previous one: `Prepared::into_moved`
updates the AIC's moved rows and columns (rows byte for byte the
edited file's own sweep, one full assembly for each Mach number, whatever the reference points (T3633):
`volar_aero::full_assemblies`, `sweep_chain_count.rs`); with `fast`,
`Prepared::into_moved_fast` solves through its chain's first setup's bordered
factors (rows to 1e-10 of each column's peak, `sweep_chain.rs`), and a
design-change set of at least `CHAIN_BATCH_MIN` states takes the fast
path, a smaller one exact solves. A chain goes on in several strands
side by side (T3438, T3594), one for each thread and geometry left, with at
most 512 MB of matrices for all of them: the same rows, byte for byte. (Exact,
on four threads: vanilla's fin at 60 angles 0.14 s instead of 0.31, b737's at
12 angles 1.1 s instead of 1.4, and its wing the same; setups of their own,
T3585, are slower than that at every share of the lattice and on every size
measured.) With `fast` a move of more than half the lattice gets fresh setups. `run_sweep_file_points` runs the same file at
given points only (one value per axis, in the axes' order; `volar sweep
--rerun-failed`, tested in volar-cli);
`rerun_failed_csv` reruns a CSV's failed rows that way and returns the
table with those rows replaced, or a `RerunError` when the CSV is
unreadable or its columns don't match the file. `failed_parameters` makes the
same checks and returns the failed points as `[[parameter]]` tables, as
the editor's "Copy as parameters" copies them
(`sweep_failed_parameters.rs`). `sweep_file_refusal` (T2780) gives what the run refuses before its first point, without solving. `first_neutral_point` (T3766) solves the first point alone, with the model changed as the caller says, for the note about wake cores. `checked_sweep_file` makes the same reads and checks
without solving and returns the parsed file with its model, mass and run
paths (`volar sweep --dry-run`). `dry_run_groups` (T1556, T1892) counts
the geometries and design sets the points make (`PointGroups` from
`point_groups`, re-exported from `volar_io::sweep` with `RUN_CASE_NAMES`;
1 and 1 for a sweep of run-case names only), for the dry run, the
Python `sweep_points` and the editor's preview. `sweep_models` (T1552)
gives the points' edited models themselves (`SweepModels`), for
`volar sweep --models`; `row_model` (T3143) gives that of one row of the
sweep's CSV (`RowModel`), for the editor's Ctrl+click on a row. With the
`[output]` key `sensitivities` it adds `d(COLUMN)/d(PATH)` columns
(`sensitivity_column` names them, and `sensitivity_error_column` the
error column that `sensitivity_tol` adds per path), each cell `geomsens::sensitivities`
of the row's edited file at the row's state
(`sweep_sensitivity_columns.rs`); the rows of one geometry, Mach number and
reference point share its setups (`geomsens::sensitivities_at` and
`estimated_sensitivities_at`, T1611, and of trimmed rows
`trimmed_sensitivities_at`, T3601, both from the setup that solved the rows,
T3602, `sweep_sensitivity_count.rs`). The places of one Mach number share its
matrices and factors, also in trimmed sweeps (T3632, `sweep_places_count.rs`). With section polars both take the
trimmed path, each side with the polars on its own mesh (T3413). `base_sensitivities` gives the base
run case's own sensitivities with error bounds, and
`base_sensitivities_csv` their text (`volar sweep --sensitivities`,
T1558; the tolerance is `DEFAULT_SENSITIVITY_TOL` when nobody gives
one, the path `ALL_PATHS` means every one but the header values a run case
holds its own of, `sensitivity_header.rs`, which `base_sensitivity_paths` lists without
solving anything, T3923, and `SHAPE_PATHS` those that
change the airplane's shape, and
`pick_sensitivity_columns` keeps some columns and `sort_sensitivities`
puts the strongest paths first, `sensitivity_sort.rs`).
`doubled_sensitivities` gives the same table for the model at twice its
vortex counts (`convergence::doubled`), and `doubled_sensitivities_csv` the
text with both (`--doubled`, T3398). A base case that needs trim
(`alpha -> CL`) gives `sweep_file_csv_trimmed`'s text instead (T1553):
each point sets its parameters as `volar trim` sets its options (a
run-case variable or control parameter becomes direct at the value) and
is trimmed with EXEC from a fresh session's state, bit for bit what
`volar_aero::exec::exec` gives (`sweep_trimmed.rs`), points of one
geometry, Mach number and reference point sharing their setup, whose matrices serve
the other reference points (T3633) and which moves on to the next geometry (T2831, `sweep_chain_trimmed.rs`), each thread moving a
copy of the first geometry's (T3611), as many as 512 MB hold, or 4 GB with
the mesh error or sensitivity columns; below `CHAIN_ALONE_MIN` vortices the
progress is told after about 32 rows of each thread; after the outputs come `ITERATIONS_COLUMN` (`iterations`, the Newton steps) and a
`trim_column` (`trim(alpha)`, `trim(elevator)`) per variable still
trimmed, in the run file's units, a `TARGET_NAMES` parameter (`CL`, `CY`,
`Cl`, `Cm`, `Cn`; T1560) sets the value its variable is trimmed to at each
point (`sweep_targets.rs`; `parameter_column` names its column
`target(CL)`), and a failed trim leaves AVL's message
(`Cannot trim.  Alpha too large. ...`) in `error`, with the control that
moves nothing (`IdleControl`) where one can't hold its moment. With any of
the `MODE_COLUMNS` in `[output]` (T1554) every point goes this way, and
its `ModeBase` (the base case's `PARVAL` and the mass file's length
unit) builds each point's system as `volar modes` does (docs/sweep.md,
"Mode columns"); `LEVEL_COLUMNS` names the six level columns, which `level_needs_hq` refuses
without their category and class, and `LEVEL_WORDS` says what each number 1 to 4
means, as `volar sweep --summary` and Python's `volar.LEVELS` give it
(T1987). `PAST_MCR` and the `MESH_ERRORS` columns (`CL_mesh_error`,
`CDind_mesh_error`; T2828, `convergence::Doubled`, set up once for the points that share a setup, T2829, and moved with it from geometry to geometry, T3390, with `fast` without factoring it again, T3609; the states of a setup in one pass, T3582) go this
way too (docs/sweep.md), as do the `PART_COLUMNS` about one surface, body or control: `part_column` gives the name
in one and its `PartValue`, the flow the surface gets from the others (T3259,
`lag::NormalwashParts::from_others`) or its part of one of the
`PART_DERIVATIVES` (T3277, `Solution::shares`), the `CONTROL_DERIVATIVES` by one
control's deflection (T3300), or how much one of the `MARGIN_DERIVATIVES` has left before a mode turns
unstable (T3155, `is_margin`; from the modes' system), and the `MORE_DERIVATIVES` of the
whole airplane that `DERIVATIVES` leaves out (T3280) and the `BALANCE_COLUMNS`
`neutral_point` and `static_margin` (T3312), which `whole_column` tells apart, the columns
about a pull-up (T3944, `is_pull_up`: `per_g(CONTROL)`, `maneuver_point`, `maneuver_margin`; `volar_aero::pull_up::per_g`; `case_refusals` names what the run case lacks for them and, T3941, for the modes, `takes_modes`), and so does a sweep with a `load_factor` (T3959: `RunTables::fly_level` of volar-io trims the base run case to it, and each point whose `Sref` or `Cref` moves again; `load_factor_refusals` and `load_factor_holds` say what can't go with it, and `drops_trim` which of the run case's trims a path drops) and one with section polars (T2992): its
`PolarBase` holds the side file's tables and what the strips' Reynolds
numbers need, and the table gets `WAVE_DRAG_COLUMN` (`cdw`) and
`volar_aero::polar::CLAMPED_COLUMN`, and where the file asks for them the
`STALL_COLUMNS` (`stall_margin`, `stalled_strips`, `made_up_strips`; T3667, T3694,
`strip_stall::raised_to` and `strip_stall::least_margin`). With `extend_polars = true` (T3674) those two read the polars carried on past stall by `extend_polars::extended`, `bare_flaps` (`BareFlaps`, T3770) names the flaps without a flap table that turn strips with a polar (`bare_flaps_of` for a text that isn't saved, T3795), and `extended_polars` gives what is made up in them (`extend_polars::own_ends` and `extend_polars::made_up` which strips of a state read it). `run_sweep_file_noted` also gives the `StallGaps` (T4022), the rows that have no stall state and why the first has none. A `RunSweepError`
names an unreadable file by its resolved path and a run case that does
not exist. A sweep with more points than its `max_points`
is refused before anything is loaded. Its `fast` argument (`Option<bool>`) picks the
solve path; `None` takes the file's `fast` key (default `false`). `exact_column` (T3406)
names the first output column that sends every point through AVL's trim loop, where the
fast path is for the sensitivities alone. `trimmed_names` (T3416) names the variables that a
run case trims, as its file does, and `base_case_notes` (T3940) says what `volar check` notes of the
base run case's center of gravity and inertias, less what the sweep sets. `run_sweep_file_to` also writes the text to
the `[output]` `csv` file (resolved from the sweep file's folder) and
returns a `SweepOutput`: `SweepOutput::Written` with its path, or `SweepOutput::Text` when
no `csv` is named; nothing is written when the sweep fails.
`sweep_file_csv_with` and `run_sweep_file_with` take a
`progress(done, total)` callback, called after every few points, as many as
there are threads (T1583, T2805;
the last call is `(total, total)`; none for a refused sweep).
`solve_grid_with` is `solve_grid` with such a callback, `progress(done)`, and
OPER's force options (`ForceOptions`, T3178) for every state, and
`solve_states` is that with design changes of each state's own (T3379).
The `volar sweep` command only wires it up. `read_sweep_file_csv` reads the
text back into a `SweepFileTable` (parameter paths, output columns, a
`SweepFileRow` per row with its values and outputs bit for bit or its error text), for scripts and
the sweep editor; a ragged row or a bad header is a `SweepCsvError` with
its line. `sweep_summary` reads the same text and gives a `SweepSummary`: the
solved and failed row counts and, per output column, a `ColumnRange` with
the least and greatest value and its row (from 1; NaN takes no part, the first row wins a tie). `best_rows` finds the rows of a table with an
output's least or greatest value, in all or per parameter value
(`BestRows`, `sweep_best.rs`); `best_between` then gives the least or greatest
point of the parabola through each and the two rows beside it (`BestBetween`, a
`Vertex` per row, or in its `beside` why the row stands `Alone`; T3283), and `first_rows` the first row where an
output reaches a value (`FirstRows`, with an `Unreached` for each parameter
value whose rows never do, `sweep_first.rs`); `between_rows` then gives the
value of the varying parameter where a straight line from the row before
meets that value (`BetweenRows`, one `Between` per row). `sweep_where::rows_where`
(T3811) keeps the rows of a table that fit every `Condition` (a column, a
`Compare` and a number, read from a text such as `Mach = 0.3`), each with its
`number` in the file, for these searches and for `table_summary`, which is
`sweep_summary` of a table (`sweep_where.rs`). With the `serde`
feature (on by default) both serialize, a range as `[value, row]` and a
column without one as `null`, for the sweep editor.

## How close the fast path is

`solve_fast` and `solve_batch` reuse the setup's unit velocities, so their totals equal a fresh solve's to round-off rather than bit for bit. On every sample with a solver dump, at three states each (alpha, beta, rates at the file's Mach number and reference point), the largest gap in the totals over the fresh solve's peak is below 1e-15 on Linux; each sample's bound below is ten times its measured gap (at least 1e-17), as a power of ten; the deflected columns are the same at states with every control at 3 degrees and every design variable at 0.5, and the derivative columns bound the largest gap in the totals' derivatives (u, d and g columns of CF, CM, CL, CD and CY) over their peak, at the undeflected and at the deflected states, and the surface columns bound the largest gap in every surface's loads (images included) over their peak across the surfaces at the undeflected states, and the strip columns the same for every strip's force, moments and spanloading CNC, and the hinge columns the same for the hinge moments and their derivatives at the deflected states (none: the sample has no control). The Trefftz-plane forces and their derivatives need no column: they come from the circulation alone, which the fast path shares, and the test finds them bit for bit equal on every sample; so are the bodies' loads (forces, panel loads and unit derivatives) on the four samples with bodies (bd, supra, sub, supra-big), which come from the source strengths and the freestream (`fast_path_bound.rs` in crates/volar-aero/tests). `gap` and `h`, whose off-glibc results move most against AVL, are no worse than the others here. The bounds were measured with glibc's libm; with another one (Windows, macOS, the musl CI job) the test allows ten times each and at least 1e-15 (btest's totals measured 1.2e-16 under musl against its 1e-16; Kaishi's choice, 2026-12-20, T1330).

| Sample | Bound | Largest gap on Linux | Bound, deflected | Largest gap deflected | Bound, derivatives | Largest gap derivatives | Bound, derivatives deflected | Largest gap derivatives deflected | Bound, surfaces | Largest gap surfaces | Bound, strips | Largest gap strips | Bound, hinges | Largest gap hinges |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| vanilla | 1e-15 | 3.0e-17 | 1e-15 | 3.9e-17 | 1e-15 | 9.2e-17 | 1e-15 | 4.6e-17 | 1e-15 | 2.4e-17 | 1e-14 | 1.9e-16 | 1e-15 | 1.3e-17 |
| plane | 1e-15 | 2.6e-17 | 1e-15 | 1.3e-17 | 1e-15 | 2.1e-17 | 1e-15 | 1.6e-17 | 1e-15 | 3.9e-17 | 1e-15 | 9.8e-17 | 1e-16 | 3.8e-21 |
| bd | 1e-14 | 2.1e-16 | 1e-14 | 1.0e-16 | 1e-14 | 2.1e-16 | 1e-14 | 1.2e-16 | 1e-14 | 1.8e-16 | 1e-14 | 6.5e-16 | 1e-15 | 1.6e-17 |
| b737 | 1e-14 | 7.2e-16 | 1e-14 | 6.6e-16 | 1e-14 | 3.5e-16 | 1e-14 | 6.8e-16 | 1e-13 | 1.0e-15 | 1e-13 | 2.1e-15 | 1e-14 | 2.8e-16 |
| testdes | 1e-15 | 1.0e-17 | 1e-15 | 1.8e-17 | 1e-15 | 2.2e-17 | 1e-15 | 2.2e-17 | 1e-15 | 1.0e-17 | 1e-15 | 5.8e-17 | none | none |
| supra | 1e-14 | 3.7e-16 | 1e-14 | 1.7e-16 | 1e-15 | 7.4e-17 | 1e-14 | 1.4e-16 | 1e-14 | 1.1e-16 | 1e-14 | 4.5e-16 | 1e-15 | 3.7e-17 |
| testcdcl-section | 1e-16 | 6.2e-18 | 1e-16 | 6.2e-18 | 1e-14 | 1.7e-16 | 1e-14 | 1.7e-16 | 1e-16 | 6.2e-18 | 1e-15 | 4.9e-17 | none | none |
| testcdcl_surface | 1e-15 | 1.0e-17 | 1e-15 | 1.0e-17 | 1e-15 | 3.2e-17 | 1e-15 | 3.2e-17 | 1e-15 | 1.2e-17 | 1e-15 | 5.1e-17 | none | none |
| btest | 1e-16 | 2.5e-18 | 1e-16 | 2.5e-18 | 1e-15 | 1.8e-17 | 1e-15 | 1.8e-17 | 1e-16 | 5.6e-18 | 1e-15 | 6.9e-17 | none | none |
| btest2 | 1e-15 | 4.0e-17 | 1e-15 | 4.0e-17 | 1e-14 | 2.7e-16 | 1e-14 | 2.7e-16 | 1e-15 | 8.1e-17 | 1e-15 | 9.0e-17 | none | none |
| circle | 1e-15 | 1.5e-17 | 1e-15 | 1.5e-17 | 1e-15 | 1.7e-17 | 1e-15 | 1.7e-17 | 1e-15 | 1.5e-17 | 1e-14 | 2.8e-16 | none | none |
| ellip | 1e-16 | 5.8e-18 | 1e-15 | 3.3e-17 | 1e-15 | 1.9e-17 | 1e-15 | 3.8e-17 | 1e-16 | 5.8e-18 | 1e-15 | 1.3e-17 | 1e-16 | 0.0e0 |
| ellip2 | 1e-17 | 3.1e-19 | 1e-16 | 6.1e-19 | 1e-16 | 5.3e-19 | 1e-16 | 1.1e-18 | 1e-16 | 3.1e-19 | 1e-15 | 2.7e-17 | 1e-16 | 0.0e0 |
| h0 | 1e-16 | 5.8e-18 | 1e-16 | 3.8e-18 | 1e-16 | 9.8e-18 | 1e-15 | 3.9e-17 | 1e-15 | 2.2e-17 | 1e-15 | 5.4e-17 | 1e-16 | 2.6e-18 |
| h05 | 1e-16 | 8.5e-18 | 1e-15 | 1.5e-17 | 1e-15 | 5.6e-17 | 1e-15 | 1.4e-17 | 1e-15 | 1.6e-17 | 1e-14 | 1.3e-16 | 1e-16 | 0.0e0 |
| h10 | 1e-15 | 1.4e-17 | 1e-16 | 6.0e-18 | 1e-15 | 1.1e-17 | 1e-16 | 5.7e-18 | 1e-15 | 1.3e-17 | 1e-15 | 6.8e-17 | 1e-16 | 0.0e0 |
| h20 | 1e-16 | 3.1e-18 | 1e-15 | 1.1e-17 | 1e-15 | 2.0e-17 | 1e-15 | 2.0e-17 | 1e-16 | 5.3e-18 | 1e-15 | 6.7e-17 | 1e-16 | 0.0e0 |
| har | 1e-17 | 6.5e-19 | 1e-16 | 6.5e-19 | 1e-15 | 3.6e-17 | 1e-15 | 3.6e-17 | 1e-15 | 6.2e-17 | 1e-14 | 1.8e-16 | none | none |
| hers | 1e-15 | 1.7e-17 | 1e-15 | 1.3e-17 | 1e-15 | 4.2e-17 | 1e-14 | 1.7e-16 | 1e-15 | 1.9e-17 | 1e-14 | 2.0e-16 | 1e-16 | 0.0e0 |
| hers-zimg05 | 1e-15 | 5.5e-17 | 1e-15 | 5.5e-17 | 1e-15 | 4.3e-17 | 1e-15 | 4.3e-17 | 1e-15 | 5.3e-17 | 1e-14 | 1.1e-16 | none | none |
| hers-zsym05 | 1e-15 | 1.8e-17 | 1e-15 | 1.2e-17 | 1e-15 | 4.1e-17 | 1e-15 | 8.1e-17 | 1e-15 | 2.8e-17 | 1e-14 | 2.3e-16 | 1e-14 | 2.2e-16 |
| hershey | 1e-16 | 9.5e-18 | 1e-16 | 4.9e-18 | 1e-15 | 4.2e-17 | 1e-15 | 2.1e-17 | 1e-15 | 1.2e-17 | 1e-15 | 7.4e-17 | 1e-16 | 0.0e0 |
| sample | 1e-15 | 2.2e-17 | 1e-15 | 2.2e-17 | 1e-14 | 1.5e-16 | 1e-14 | 1.5e-16 | 1e-15 | 1.8e-17 | 1e-15 | 7.4e-17 | none | none |
| square | 1e-15 | 3.0e-17 | 1e-15 | 3.0e-17 | 1e-15 | 2.7e-17 | 1e-15 | 2.7e-17 | 1e-15 | 3.0e-17 | 1e-15 | 5.6e-17 | none | none |
| sub | 1e-17 | 1.8e-19 | 1e-16 | 0.0e0 | 1e-14 | 1.7e-16 | 1e-15 | 4.4e-17 | 1e-15 | 2.8e-17 | 1e-16 | 8.0e-18 | 1e-14 | 1.6e-16 |
| sweeptest | 1e-16 | 7.2e-18 | 1e-16 | 7.2e-18 | 1e-15 | 2.9e-17 | 1e-15 | 2.9e-17 | 1e-16 | 7.2e-18 | 1e-15 | 9.3e-17 | none | none |
| test | 1e-14 | 2.0e-16 | 1e-15 | 4.4e-17 | 1e-15 | 6.8e-17 | 1e-15 | 9.1e-17 | 1e-14 | 2.0e-16 | 1e-14 | 1.5e-16 | 1e-15 | 5.0e-17 |
| vanilla2 | 1e-14 | 1.2e-16 | 1e-15 | 1.4e-17 | 1e-15 | 9.1e-17 | 1e-15 | 3.5e-17 | 1e-14 | 1.2e-16 | 1e-14 | 1.5e-16 | 1e-16 | 4.5e-18 |
| wing | 1e-15 | 2.1e-17 | 1e-15 | 1.8e-17 | 1e-15 | 4.2e-17 | 1e-15 | 8.6e-17 | 1e-15 | 3.0e-17 | 1e-14 | 1.2e-16 | 1e-16 | 0.0e0 |
| asond | 1e-15 | 2.4e-17 | 1e-15 | 4.6e-17 | 1e-15 | 2.8e-17 | 1e-15 | 7.5e-17 | 1e-15 | 4.5e-17 | 1e-14 | 1.1e-16 | 1e-15 | 6.9e-17 |
| asondnaca | 1e-15 | 6.1e-17 | 1e-15 | 9.0e-17 | 1e-15 | 3.7e-17 | 1e-15 | 7.5e-17 | 1e-15 | 4.5e-17 | 1e-14 | 1.5e-16 | 1e-15 | 6.9e-17 |
| al | 1e-14 | 1.5e-16 | 1e-15 | 7.3e-17 | 1e-14 | 1.2e-16 | 1e-14 | 1.2e-16 | 1e-14 | 1.9e-16 | 1e-14 | 4.2e-16 | 1e-15 | 1.3e-17 |
| allegro | 1e-14 | 1.5e-16 | 1e-15 | 7.3e-17 | 1e-14 | 1.2e-16 | 1e-14 | 1.2e-16 | 1e-14 | 1.9e-16 | 1e-14 | 4.2e-16 | 1e-15 | 1.3e-17 |
| h03 | 1e-16 | 5.3e-18 | 1e-14 | 3.1e-16 | 1e-15 | 1.2e-17 | 1e-15 | 3.5e-17 | 1e-15 | 1.9e-17 | 1e-14 | 2.0e-16 | 1e-16 | 0.0e0 |
| suprabad | 1e-14 | 5.6e-16 | 1e-14 | 3.3e-16 | 1e-14 | 1.5e-16 | 1e-14 | 2.9e-16 | 1e-14 | 3.4e-16 | 1e-14 | 6.0e-16 | 1e-15 | 1.8e-17 |
| longwing | 1e-14 | 1.6e-16 | 1e-14 | 1.5e-16 | 1e-15 | 6.6e-17 | 1e-14 | 2.6e-16 | 1e-14 | 1.4e-16 | 1e-14 | 9.6e-16 | 1e-16 | 0.0e0 |
| ow | 1e-14 | 2.3e-16 | 1e-14 | 2.3e-16 | 1e-14 | 2.7e-16 | 1e-14 | 2.7e-16 | 1e-14 | 2.0e-16 | 1e-14 | 4.7e-16 | none | none |
| h6 | 1e-15 | 1.7e-17 | 1e-15 | 1.7e-17 | 1e-15 | 5.2e-17 | 1e-15 | 5.2e-17 | 1e-15 | 3.0e-17 | 1e-14 | 2.0e-16 | none | none |
| ttest | 1e-15 | 4.8e-17 | 1e-15 | 6.9e-17 | 1e-14 | 1.8e-16 | 1e-15 | 9.0e-17 | 1e-14 | 1.4e-16 | 1e-14 | 2.6e-16 | 1e-15 | 1.0e-16 |
| ttest0cam | 1e-15 | 6.0e-17 | 1e-15 | 6.0e-17 | 1e-15 | 9.6e-17 | 1e-15 | 9.6e-17 | 1e-15 | 7.9e-17 | 1e-14 | 2.7e-16 | none | none |
| ellipg | 1e-15 | 3.4e-17 | 1e-15 | 3.4e-17 | 1e-15 | 3.5e-17 | 1e-15 | 3.5e-17 | 1e-15 | 3.4e-17 | 1e-15 | 5.4e-17 | none | none |
| d81 | 1e-14 | 3.2e-16 | 1e-14 | 2.2e-16 | 1e-14 | 2.4e-16 | 1e-14 | 2.4e-16 | 1e-14 | 2.5e-16 | 1e-14 | 9.4e-16 | 1e-14 | 2.2e-16 |
| supra-big | 1e-14 | 3.7e-16 | 1e-14 | 2.7e-16 | 1e-14 | 3.0e-16 | 1e-14 | 1.5e-16 | 1e-14 | 2.3e-16 | 1e-13 | 1.4e-15 | 1e-14 | 1.4e-16 |
| hers-gp10 | 1e-16 | 7.0e-18 | 1e-15 | 3.4e-17 | 1e-14 | 1.7e-16 | 1e-15 | 2.2e-17 | 1e-15 | 4.1e-17 | 1e-14 | 2.1e-16 | 1e-14 | 1.1e-16 |
| d81t | 1e-14 | 1.2e-16 | 1e-14 | 3.1e-16 | 1e-14 | 2.9e-16 | 1e-14 | 1.9e-16 | 1e-14 | 3.1e-16 | 1e-13 | 1.8e-15 | 1e-15 | 3.2e-17 |
| h | 1e-15 | 1.8e-17 | 1e-15 | 1.7e-17 | 1e-15 | 3.5e-17 | 1e-15 | 7.1e-17 | 1e-15 | 2.9e-17 | 1e-14 | 1.9e-16 | 1e-16 | 0.0e0 |
| gap | 1e-15 | 4.4e-17 | 1e-15 | 4.4e-17 | 1e-15 | 8.3e-17 | 1e-15 | 8.3e-17 | 1e-15 | 4.4e-17 | 1e-14 | 2.3e-16 | none | none |
| vanilla-m03 | 1e-15 | 2.3e-17 | 1e-15 | 2.5e-17 | 1e-15 | 9.0e-17 | 1e-15 | 9.0e-17 | 1e-15 | 3.0e-17 | 1e-14 | 1.1e-16 | 1e-14 | 2.3e-16 |
| vanilla-m06 | 1e-15 | 3.5e-17 | 1e-15 | 3.2e-17 | 1e-15 | 8.2e-17 | 1e-15 | 8.2e-17 | 1e-15 | 8.1e-17 | 1e-15 | 8.2e-17 | 1e-14 | 1.8e-16 |
| vanilla-m08 | 1e-14 | 2.3e-16 | 1e-15 | 3.0e-17 | 1e-15 | 1.8e-17 | 1e-15 | 7.2e-17 | 1e-15 | 3.2e-17 | 1e-14 | 1.2e-16 | 1e-14 | 1.4e-16 |

### Largest gaps under musl

The same gaps measured with musl's libm (the CI job `test off glibc
(musl libm)`, which rounds like Windows' and macOS'), for the headroom of
T1330's off-glibc bounds (ten times each bound above, at least 1e-15);
`fast_path_bound.rs` checks them under musl to the two digits printed. They
are an x86-64 processor's; an ARM one rounds otherwise, so there (the CI job
`test on ARM (musl libm)`) the test checks each measured gap against those
bounds instead (T3331).

| Sample | Gap | Gap deflected | Gap derivatives | Gap derivatives deflected | Gap surfaces | Gap strips | Gap hinges |
|---|---|---|---|---|---|---|---|
| vanilla | 4.2e-17 | 2.0e-16 | 9.3e-17 | 1.8e-16 | 4.1e-17 | 7.4e-17 | 1.1e-16 |
| plane | 9.8e-18 | 2.6e-17 | 1.0e-17 | 2.1e-17 | 1.9e-17 | 8.2e-17 | 1.2e-19 |
| bd | 1.1e-16 | 1.2e-16 | 2.1e-16 | 1.2e-16 | 9.0e-17 | 5.6e-16 | 1.6e-17 |
| b737 | 4.3e-16 | 4.0e-16 | 1.7e-16 | 5.8e-16 | 8.2e-16 | 2.1e-15 | 3.3e-16 |
| testdes | 1.0e-17 | 1.8e-17 | 2.2e-17 | 2.2e-17 | 1.0e-17 | 5.8e-17 | none |
| supra | 1.1e-16 | 2.5e-16 | 3.0e-16 | 1.4e-16 | 1.2e-16 | 5.3e-16 | 3.6e-17 |
| testcdcl-section | 6.2e-18 | 6.2e-18 | 1.7e-16 | 1.7e-16 | 6.2e-18 | 4.9e-17 | none |
| testcdcl_surface | 1.0e-17 | 1.0e-17 | 3.2e-17 | 3.2e-17 | 1.2e-17 | 5.1e-17 | none |
| btest | 1.2e-16 | 1.2e-16 | 2.0e-16 | 2.0e-16 | 1.2e-16 | 6.9e-17 | none |
| btest2 | 2.6e-17 | 2.6e-17 | 1.4e-16 | 1.4e-16 | 4.0e-17 | 2.0e-16 | none |
| circle | 1.5e-17 | 1.5e-17 | 1.7e-17 | 1.7e-17 | 1.5e-17 | 2.8e-16 | none |
| ellip | 1.8e-16 | 2.1e-17 | 3.8e-17 | 3.8e-17 | 1.8e-16 | 1.5e-17 | 0.0e0 |
| ellip2 | 9.8e-19 | 6.7e-19 | 1.1e-18 | 5.3e-19 | 6.2e-19 | 1.7e-17 | 0.0e0 |
| h0 | 1.2e-17 | 2.0e-17 | 2.0e-17 | 2.0e-17 | 2.2e-17 | 1.7e-16 | 0.0e0 |
| h05 | 1.7e-17 | 1.5e-17 | 2.8e-17 | 2.8e-17 | 3.2e-17 | 1.4e-16 | 0.0e0 |
| h10 | 1.4e-17 | 1.2e-17 | 2.3e-17 | 4.6e-17 | 1.3e-17 | 1.1e-16 | 0.0e0 |
| h20 | 2.6e-18 | 1.1e-17 | 1.0e-17 | 2.0e-17 | 1.2e-17 | 6.7e-17 | 0.0e0 |
| har | 2.1e-16 | 2.1e-16 | 1.8e-17 | 1.8e-17 | 6.2e-17 | 2.7e-16 | none |
| hers | 4.7e-18 | 2.0e-16 | 4.2e-17 | 4.2e-17 | 1.3e-17 | 1.9e-16 | 0.0e0 |
| hers-zimg05 | 2.8e-17 | 2.8e-17 | 4.3e-17 | 4.3e-17 | 4.0e-17 | 2.3e-16 | none |
| hers-zsym05 | 1.3e-17 | 1.2e-17 | 4.1e-17 | 1.6e-16 | 3.8e-17 | 2.0e-16 | 5.3e-23 |
| hershey | 6.3e-18 | 1.8e-16 | 2.1e-17 | 4.2e-17 | 1.3e-17 | 1.1e-16 | 0.0e0 |
| sample | 2.2e-17 | 2.2e-17 | 9.1e-18 | 9.1e-18 | 1.2e-17 | 7.4e-17 | none |
| square | 3.0e-17 | 3.0e-17 | 2.7e-17 | 2.7e-17 | 3.0e-17 | 5.6e-17 | none |
| sub | 3.6e-19 | 0.0e0 | 4.4e-17 | 4.4e-17 | 2.8e-17 | 1.1e-17 | 8.2e-17 |
| sweeptest | 1.4e-17 | 1.4e-17 | 1.1e-16 | 1.1e-16 | 1.4e-17 | 9.3e-17 | none |
| test | 1.6e-16 | 1.7e-16 | 2.3e-17 | 6.8e-17 | 1.3e-16 | 1.3e-16 | 1.9e-16 |
| vanilla2 | 1.8e-17 | 2.0e-17 | 2.3e-17 | 2.3e-17 | 1.5e-17 | 9.8e-17 | 4.7e-17 |
| wing | 4.3e-17 | 3.5e-17 | 8.5e-17 | 8.6e-17 | 5.9e-17 | 1.3e-16 | 6.1e-17 |
| asond | 1.3e-16 | 4.0e-17 | 3.8e-17 | 7.6e-17 | 1.3e-16 | 1.7e-16 | 1.4e-16 |
| asondnaca | 3.4e-17 | 9.0e-17 | 7.5e-17 | 3.0e-16 | 4.5e-17 | 9.8e-17 | 3.4e-17 |
| al | 4.5e-17 | 7.3e-17 | 1.2e-16 | 1.2e-16 | 4.6e-17 | 3.8e-16 | 1.7e-18 |
| allegro | 4.5e-17 | 7.3e-17 | 1.2e-16 | 1.2e-16 | 4.6e-17 | 3.8e-16 | 1.7e-18 |
| h03 | 2.1e-17 | 1.6e-16 | 1.8e-17 | 1.4e-16 | 3.4e-17 | 2.3e-16 | 0.0e0 |
| suprabad | 1.9e-16 | 1.7e-16 | 3.0e-16 | 1.4e-16 | 1.1e-16 | 6.0e-16 | 1.8e-17 |
| longwing | 1.6e-16 | 1.5e-16 | 6.6e-17 | 2.6e-16 | 1.4e-16 | 9.6e-16 | 0.0e0 |
| ow | 6.7e-17 | 6.7e-17 | 2.7e-16 | 2.7e-16 | 7.4e-17 | 4.1e-16 | none |
| h6 | 1.6e-17 | 1.6e-17 | 2.6e-17 | 2.6e-17 | 2.3e-17 | 1.4e-16 | none |
| ttest | 1.5e-16 | 9.3e-17 | 9.0e-17 | 9.0e-17 | 1.3e-16 | 2.1e-16 | 4.7e-17 |
| ttest0cam | 4.8e-17 | 4.8e-17 | 9.0e-17 | 9.0e-17 | 1.6e-16 | 2.3e-16 | none |
| ellipg | 3.4e-17 | 3.4e-17 | 3.5e-17 | 3.5e-17 | 3.4e-17 | 5.4e-17 | none |
| d81 | 4.3e-16 | 7.9e-17 | 2.4e-16 | 1.6e-16 | 3.8e-16 | 9.4e-16 | 1.1e-16 |
| supra-big | 3.7e-16 | 1.7e-16 | 1.5e-16 | 2.9e-16 | 2.3e-16 | 9.6e-16 | 1.4e-16 |
| hers-gp10 | 6.8e-18 | 6.4e-18 | 1.7e-16 | 4.3e-17 | 4.3e-18 | 3.4e-16 | 2.7e-17 |
| d81t | 3.2e-16 | 1.5e-16 | 1.5e-16 | 3.0e-16 | 3.9e-16 | 1.6e-15 | 2.2e-16 |
| h | 3.5e-17 | 1.7e-17 | 3.5e-17 | 1.4e-16 | 4.2e-17 | 1.9e-16 | 0.0e0 |
| gap | 3.5e-17 | 3.5e-17 | 8.3e-17 | 8.3e-17 | 3.5e-17 | 2.3e-16 | none |
| vanilla-m03 | 1.3e-16 | 3.3e-17 | 4.5e-17 | 2.3e-17 | 1.2e-16 | 1.4e-16 | 5.7e-17 |
| vanilla-m06 | 1.1e-16 | 2.2e-17 | 4.1e-17 | 1.6e-16 | 3.0e-17 | 8.2e-17 | 4.3e-17 |
| vanilla-m08 | 1.8e-16 | 2.8e-16 | 3.6e-17 | 7.2e-17 | 1.7e-16 | 1.5e-16 | 3.8e-17 |

Under musl 8 of the 334 gaps are above their Linux bound (the furthest, har's totals: 2.1e-16 against 1e-17), and all are within T1330's off-glibc bounds.

To refresh the two tables after a change that moves the last digits, print
their rows and paste them (with glibc's libm the first command gives the
bounds table's, with musl's the second gives the gaps table's):

```console
$ VOLAR_PRINT_TABLES=1 cargo test --release -p volar-aero --test fast_path_bound measured_rows -- --nocapture
$ VOLAR_PRINT_TABLES=1 cargo test --release --target x86_64-unknown-linux-musl -p volar-aero --test fast_path_bound measured_rows -- --nocapture
```

The first table's rows are also compared with the page in every test run
with glibc's libm, the second's with musl's.

## From the command line

`volar grid FILE.avl --vary VAR=FROM:TO:COUNT ...` runs `grid` and
`solve_grid` about a run case's state (trimmed first when the case needs
it, as `volar solve` trims) and prints `table_csv`. The variables are
`alpha` and `beta` (degrees), the rotation rate `wx`, `wy`, `wz` (geometry
axes, per unit speed and length), `mach`, `xref`, the controls by name
(degrees) and the design variables by name (a name that is both is the
control's, with a warning); `--fast` takes the fast path, `--derivatives` adds the
derivative columns, `--states TABLE.csv` solves the states a table lists
again (`read_table_csv`), and a state that fails keeps its error in the
table (exit code 1). `volar sweep --summary CSV`, with its `--best`,
`--first` and `--failed`, reads the table too. Recipes are in [cli-recipes.md](cli-recipes.md#grids-of-states).

## Tests

- `prepared_batch.rs`, `prepared_fast.rs`: the batch and the fast path.
- `sweep_table.rs`: the table round-trips; exact header and errors.
- `sweep_derivatives.rs`: the derivative columns equal the `ST`
  listing's.
- `sweep_grid.rs`: grid order, counts and errors.
- `sweep_solve_grid.rs`: Mach and Xref sweeps against single solves.
- `prepared_moved.rs`: a moved setup against a fresh one.
- `batch_listings.rs`: one MRF file per state.
- `sweep_bind.rs`: sweep-file names set their fields; unknown names.
- `sweep_file_solve.rs`: sweep-file rows against `solve_grid`.
- `sweep_file_run.rs`: a sweep file run from its path (tests/data/sweepfile).
