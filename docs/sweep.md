# Sweep files

A sweep file describes a parametric sweep in TOML (improvement plan B4,
the format Kaishi chose in T794). `volar_io::sweep::parse_sweep` reads it. AVL has no such file: this is a VOLAR addition.

```toml
[sweep]
model = "b737.avl"      # required: the .avl file
mass = "b737.mass"      # optional mass file
run = "b737.run"        # optional run file
case = 1                # optional run case, from 1
# load_factor = 2.5: see "Every point in a pull-up"
sampling = "factorial"  # "factorial" (default), "zip" or "lhs"
samples = 20            # "lhs" only, at least 1
seed = 7                # "lhs" only, an integer from 0 to 2^63 - 1
max_points = 10000      # optional: refuse a sweep with more points
# polars = "b737.polars", karman_tsien, wave_drag, extend_polars: see "Section polars and wave drag"

[[parameter]]
path = "alpha"
values = [0, 2, 4]

[[parameter]]
path = "beta"
start = -4
stop = 4
count = 5               # evenly spaced, both ends included (at least 2)

[[parameter]]
path = "Wing.section2.chord"
start = 1.0
stop = 0.0
step = -0.25            # from start while not past stop

[output]
columns = ["CL", "CD", "Cm"]
csv = "out.csv"
```

CSV header: `alpha,beta,Wing.section2.chord,CL,CD,Cm,iterations,trim(elevator),error`

## Command line

`volar sweep FILE.toml` (T801) runs a sweep file: the CSV goes to
`--output FILE`, else to the file's `csv` key (beside the sweep file),
else to standard output; an existing file needs `--force`. `--fast` or
`--exact` override the file's `fast` key, `--progress` prints `volar
sweep: N of M points` on stderr as it runs, at most once per percent (T2808), and a summary follows on
stderr (points solved and failed, the failed rows when any failed (the
first ten, T1784), then each output column's least and greatest value with
its row, and for a level column (`sp_level`, `dutch_roll_level`, `phugoid_level`, `roll_level`, `spiral_level`, `roll_spiral_level`) how many rows are at each level,
such as `2 at level 1, 1 worse` (T1915; `level_counts` in the JSON),
its least and greatest level with their meaning, such as `1 (satisfactory)`
(T1985; numbers in the JSON);
`--no-summary` leaves it out). The model's `.avl` and `.run`
warnings come first on stderr, as `volar solve` prints them; `-q`
(`--quiet`) leaves them out (T1555). Exit code 1
for a sweep the library refuses or a file that can't be written; rows
that fail are in the CSV and the summary. `volar sweep --dry-run FILE`
(T1767) makes the same checks as a run before its first solve, then
prints the points as CSV (the table's first columns: the parameters and,
since T2593, the derived values, one row per point) on stdout and `volar sweep: N points; model M, mass X, run R` on
stderr (`none` for a companion file that does not exist), then (T1556)
`volar sweep: G geometries from P` when model paths are swept or derived and `volar
sweep: D design sets from X` when design variables are, solving
nothing (T2206: a `Mach` parameter value outside 0 <= Mach < 1 gets
`volar sweep: warning: point N: Mach ...` on stderr, as the run would
fail that point; T2213: a real run prints the same warnings before solving,
unless `--quiet`, and writes those points as failed rows; T2218: past ten
such points both print the first ten and `volar sweep: warning: N of M
points are outside the subsonic range 0 <= Mach < 1 (the first 10
shown)`); with `--json` (T1769) one JSON object instead
(`docs/schema/sweep-dry-run.schema.json`). `volar sweep --summary CSV`
(T1307) prints the summary of a CSV a sweep wrote without solving again,
on standard output; with `--json` as one object
(`docs/schema/sweep-summary.schema.json`, T1309). `--summary CSV --failed`
(T1785) prints only the CSV's header line and its failed rows' lines, as
in the file, and `--summary CSV --best CD` (T2601) the header and the row
where CD is least (`--greatest`: greatest; `--per PARAMETER`: one row for
each value of that parameter; `CL` also names the column `target(CL)`).
With `--between` (T3283) it prints instead where the parabola through that row
and the two beside it is least or greatest, and the output there. That is as
good as the sweep is fine: on b737.avl `--best e --greatest --between` over
`alpha` gives 2.72 degrees with steps of 2, 2.04 with steps of 0.5 and 1.99 with
steps of 0.1, so halve the step until the answer stays.
`--summary CSV --first past_mcr=0` (T2689) prints the header and the first
row where the output reaches the value or crosses it, with `--per` too;
`--between` (T2692) prints instead the parameter's value where a straight
line from the row before meets the value (for `stall_margin`, the line through
the last two rows before the stall, T3676, and for a value below 0 the one
from the stall to the row past it, T3683). `--where "Mach = 0.3"` (T3811) keeps
of the CSV's rows only those that fit, for the summary (`3 of 12 points: ...`),
`--failed`, `--best` and `--first`: a column or `row` (its number), one of `<`,
`<=`, `=` (the same to six digits), `>=` and `>`, and a number; several times,
the rows that fit all of them. The rows keep their numbers in the file, and with
one parameter held this way `--between` works on the other. `volar sweep FILE --rerun-failed CSV` (T1787) solves only
the failed rows of a CSV that FILE wrote (its parameter columns and points
must be FILE's) and writes the whole table with those lines replaced, the
others as in the file, where a sweep writes its CSV (`--output`, the csv
key with `--force` to replace it in place, or standard output). With exact
solves (the default) the result equals a fresh sweep's CSV byte for byte. Its stderr
first names the rerun (`volar sweep: 2 failed points run again: 2 solved,
0 still failed`, T1790), then the merged table's summary.
`volar sweep FILE --failed-parameters CSV` (T1803) solves nothing: it
prints the CSV's failed points as `[[parameter]]` tables (one value list
per parameter, for `sampling = "zip"`) to paste into a sweep file, with
the same checks and refusals (example below). Tests:
`crates/volar-cli/tests/sweep_cmd.rs`.

`volar sweep FILE --models DIR` (T1552) solves nothing either: it writes
each geometry of the points as an `.avl` file into the folder DIR, which
must exist, so that AVL itself can open any row's model. `model-1.avl` is
the geometry of the first point, and `models.csv` names every point's model
next to its parameters (and derived values). The files each model needs come
along: copies of the sweep's mass and run files (`model-1.mass`,
`model-1.run`), so AVL starts from the same run cases, and the airfoil and
body files. Those keep their names, except that a file outside the model's
folder (`../lib/foil.dat`) is written into DIR under its last part, and one
named by an absolute path is not copied. A file already there that would
change needs `--force`; without it nothing is written. The swept run-case
values and controls are not in the models: set them in AVL (`a a 2`). AVL
3.52 gives the sweep's totals for the models of b737's sweep in
`tests/data/sweepmodels` (`crates/volar-cli/tests/sweep_models.rs`).

Example (T1804, run by `crates/volar-cli/tests/sweep_cmd.rs`): for the
sweep of `tests/data/sweepfile/sweep.toml` (alpha -2, 0, 4 by rudder 0, 3)
with rows 2 and 5 of its CSV `out.csv` failed,

```sh
volar sweep sweep.toml --failed-parameters out.csv
```

prints

```toml
[[parameter]]
path = "alpha"
values = [-2, 4]

[[parameter]]
path = "rudder"
values = [3, 0]
```

Put these tables in a copy of `sweep.toml` in place of its own
`[[parameter]]` tables and add `sampling = "zip"` under `[sweep]`: `volar
sweep` on that copy solves only those two points, and its two rows equal
rows 2 and 5 of a fresh sweep byte for byte.

Every CSV that `volar` writes holds the names of surfaces and bodies and the
error messages exactly as they are, so that a program reads them back. A
spreadsheet takes a cell that begins with `=`, `+`, `-` or `@` for a formula:
import the text columns of a file made from someone else's model as text. The
VS Code panels' **Copy** buttons put an apostrophe before such a cell (T3076).

`--parquet FILE` (T800) also writes the table as one Parquet file
(`volar_cli::sweep_parquet`): one column per CSV column under the CSV's
names, parameters `REQUIRED DOUBLE`, outputs `OPTIONAL DOUBLE` (null in a
failed row) and `error` an optional UTF-8 string with the failed row's
message; values equal the CSV's bit for bit, pages are plain and
uncompressed. An existing file needs `--force`. `volar grid --parquet FILE`
(T1580) writes a grid's table by the same rules, and `volar polars --parquet
FILE` (T2614) the strips' polars. Tests:
`crates/volar-cli/tests/sweep_parquet.rs`, and
`python/volar-py/tests/test_parquet.py`, which reads the three commands'
files with Apache Arrow's reader (pyarrow, T2618).

### Checks before the first solve

`volar sweep`, `volar sweep --dry-run` and `volar check FILE.toml` (T2223,
which prints `FILE: sweep file OK, N points` instead of the points, and
under it, indented, what the sweep uses, T2758) refuse
a sweep file, before the model is built, at the first of these checks that
fails, in this order (T1941). Each message below is what a dry run prints after `volar sweep: `
for the sweep over `tests/data/sweepfile` (one parameter, `alpha` over
-2, 0 and 4, and one column) with one thing changed; `...` stands for
the system's own message, which differs between systems.

1. The file must parse: an unknown key gives ``line 5: unknown key `nope` in [sweep]``.
2. The points must fit `max_points`: ``line 5: the sweep has 3 points, more than max_points = 2``.
3. The model must read: ``line 2: model file gone.avl: ...``.
4. A named mass file must read: ``line 5: mass file gone.mass: ...``.
5. A named run file must read: ``line 3: run file gone.run: ...``.
6. A named polars file must read (T2992): ``line 5: polars file gone.polars: ...``.
7. A stall column (`stall_margin`, `stalled_strips`, `made_up_strips`) needs `polars` in `[sweep]` (T3667): ``line 11: column `stall_margin` needs section polars ([sweep] `polars`)``.
8. A level column (`sp_level`, `dutch_roll_level`, `phugoid_level`, `roll_level`, `spiral_level`, `roll_spiral_level`) needs the levels when the mass file reads: ``line 11: mode column `sp_level` needs [output] `hq_category` and `hq_class` (such as "A" and "IIL")``.
9. No derived expression may divide by zero at a point (T1936): ``line 13: `expr` of `Cref` divides by zero``.

After these all three (the check since T2780, the dry run since T2781,
neither of which solves anything) load the model and refuse, with their
lines, an
output column it does not know, a mode column without a mass file or a run
case with a speed, a mass and inertias, a column about a pull-up without the
run case's speed and weight, a
sensitivity path, parameter path or derived path the model does not
have, and a name that is no run-case, control or design variable. The
VS Code editor marks the same problems on their lines while you type
(`docs/vscode-model.md`).

`volar sweep` stops with the first refusal. `volar check` and `volar sweep
--dry-run` (T3251) tell it and then, from the top, every other
`[[parameter]]` and `[[derived]]` table, sensitivity and lag pair that is
refused, unequal counts and the first fault of `[output]` (T3078,
`volar_io::sweep::sweep_refusals`), and every column that no sweep has (T3256,
`volar_aero::sweep::column_refusals`; only the first lists the known ones,
T3264), one line each, and the editor marks them
all, each with its own quick fix (T3082). An expression is not told for the name of a parameter that is itself
refused. Tests: `crates/volar-io/tests/sweep_refusals.rs` and
`crates/volar-cli/tests/check_sweep.rs`.

One check warns instead of refusing (T2206, T2213): a `Mach` parameter
value outside 0 <= Mach < 1, which the Prandtl-Glauert correction can't
take, so its points fail and the run goes on. The dry run and the run
print, for the sweep above with a `Mach` parameter over 0.5 and 1.2,
``warning: point 2: Mach 1.2 is outside the subsonic range 0 <= Mach < 1 that the Prandtl-Glauert correction needs``
(the first ten such points, then a count), the dry run's JSON lists them
as `mach_warnings`, the VS Code editor marks the parameter's line and
offers to remove the values, the Sweeps tree shows a warning, and Python's
`sweep`, `sweep_csv` and `sweep_points` give a `UserWarning`. Test:
`crates/volar-cli/tests/sweep_checks_doc.rs`.

## Rules

- The file holds only the tables `[sweep]`, `[[parameter]]` and
  `[output]`, and each table only the keys above.
- A parameter gives either `values` (a non-empty list of finite numbers)
  or `start` and `stop` with exactly one of `count` and `step`. A `step`
  is nonzero and points from `start` to `stop`; the last value is the
  last one not past `stop` (a slack of 1e-9 of a step lets a bound reached
  by rounding count).
- `sampling = "factorial"` takes every combination; `"zip"` takes the
  k-th values together and needs equal counts; `"lhs"` (a Latin
  hypercube) needs `samples` and `seed`, and each parameter gives only
  `start` and `stop` (`stop` greater).
- `max_points`, when given, is a positive integer: `volar_aero::sweep::run_sweep_file`
  refuses a sweep with more points (`SweepFile::point_count`) before
  loading the model, naming the count and the key's line.
- `fast`, when given, is `true` or `false`: the solve path
  `run_sweep_file` takes when its caller leaves it open (default `false`).
- A parameter's `path` is swept once; an output column is listed once.
- `load_factor` (T3959) is a finite number. It can't go with what it sets
  itself (see "Every point in a pull-up").
- `hq_category` and `hq_class` (T1905) come together, with the names
  `volar modes --levels` takes (upper case).
- `sensitivity_steps` and `sensitivity_tol` (T1559) need `sensitivities`;
  each step and the tolerance must be positive, with one step per path.
- `approximate` and `rate_terms` (T1603) are `true` or `false`; `lag` is
  `"x"` or `"along"` and needs `rate_terms = true`, as `volar modes --lag`
  needs `--rate-terms`.
- `lag_pairs` (T2764) is an array of `"UPSTREAM:DOWNSTREAM"` surface names,
  each pair once, as `volar modes --lag-pairs` takes them; it needs
  `rate_terms = true` and can't go with `lag`. A name no surface of the model
  has (its own or its `YDUPLICATE` image's, `Wing (YDUP)`) is refused before
  any point runs.
- `kappa` (T2680), a positive number, is the `past_mcr` column's
  technology factor (0.87 without it); it can't go with `wave_drag`, whose
  factor the column then takes.
- `polars` (T2992) names a side file beside the sweep file, as
  `volar solve --polars` takes it. `karman_tsien` (`true` or `false`) and
  `wave_drag` (a positive number) need it, and so does `extend_polars`
  (T3674, `true` or `false`), whose `true` also needs one of the columns
  `stall_margin`, `stalled_strips` and `made_up_strips`. It can't go with
  `approximate = true` or `rate_terms = true`.
- Every refusal names its line: `line N: <message>`. TOML syntax errors
  keep the TOML parser's message.

## Writing

`volar_io::sweep::write_sweep` writes a `SweepFile` back in the layout
above (`sampling` always written, one blank line before each table, all
columns on one line), with numbers in Rust's shortest round-trip form, so
`parse_sweep` reads every value back bit for bit. The line numbers a read
gives are the written file's; writing the read-back file again gives the
same bytes. Tests: `crates/volar-io/tests/sweep_write.rs`.

## Points

`SweepFile::points` lists the sweep's points, one value per parameter in
file order:

- `factorial`: every combination, the last parameter varying fastest;
- `zip`: the k-th values of all parameters together;
- `lhs`: a Latin hypercube of `samples` points: each parameter's range is
  cut into `samples` equal strata with one point in each (at a random
  place in it), the strata shuffled per parameter (Fisher-Yates). The
  random numbers come from SplitMix64 (`volar_io::sweep::SplitMix64`)
  seeded with `seed`, so a seed gives the same points on every system.

`SweepFile::point_count` gives the number of points without building
them (`None` when it does not fit in a `usize`), so a caller can show
progress or refuse a sweep too large before solving. Tests:
`crates/volar-io/tests/sweep_point_count.rs`.

### Sampling examples

Each runs on the sub sample (`tests/data/sweepfile`: `sub.avl`, `sub.run`
and `sub.dat` beside the sweep file), base run case 1. A `zip` sweep takes
the k-th values together, so three values each give three points:
(-2, 0), (0, 3) and (4, 6):

```toml
[sweep]
model = "sub.avl"
run = "sub.run"
case = 1
sampling = "zip"

[[parameter]]
path = "alpha"
values = [-2, 0, 4]

[[parameter]]
path = "rudder"
values = [0, 3, 6]

[output]
columns = ["CL", "Cn"]
```

CSV header: `alpha,rudder,CL,Cn,error`

A `factorial` sweep (the default) takes every combination, the last
parameter varying fastest. Alpha steps by 0.1 from 0 to 0.3; three steps
of 0.1 add up to 0.30000000000000004, past 0.3 only by rounding, so the
1e-9 slack keeps it as the last value. The rudder gives 3 values from 0 to
5 (0, 2.5 and 5), so the sweep has 4 x 3 = 12 points:

```toml
[sweep]
model = "sub.avl"
run = "sub.run"
case = 1
sampling = "factorial"

[[parameter]]
path = "alpha"
start = 0
stop = 0.3
step = 0.1

[[parameter]]
path = "rudder"
start = 0
stop = 5
count = 3

[output]
columns = ["CL", "Cn"]
```

CSV header: `alpha,rudder,CL,Cn,error`

An `lhs` sweep of 4 samples, seed 7, over alpha from -2 to 4 and the
rudder from 0 to 6 degrees:

```toml
[sweep]
model = "sub.avl"
run = "sub.run"
case = 1
sampling = "lhs"
samples = 4
seed = 7

[[parameter]]
path = "alpha"
start = -2
stop = 4

[[parameter]]
path = "rudder"
start = 0
stop = 6

[output]
columns = ["CL", "Cn"]
```

CSV header: `alpha,rudder,CL,Cn,error`

Its first point is alpha = 0.3743954395421172, rudder = 0.15533992101751776
(the same on every system). Test: `crates/volar-aero/tests/sweep_doc_example.rs`.

## Run-case parameters

`volar_aero::sweep::bind_points` sets each point's values on a base run
case (`volar_aero::exec::CaseValues`, in the run file's units) and the
design changes: the names `alpha`, `beta` (degrees), `pb2V`, `qc2V`,
`rb2V`, `Mach`, `CDo` and the center of gravity `X_cg`, `Y_cg` and `Z_cg`
(in the model file's length unit; the moments are taken about it)
(`RUN_CASE_NAMES`), then the `.avl` file's control names, then its design
names. Any other name is refused with its
parameter's line and the name meant (`alpah`: did you mean `alpha`?).
`CaseValues::point` gives the operating point, as
`operating_point` does for a run case.

`X_cg` is the way to see how the stability changes with the loading: a trimmed
base case is trimmed again at each place, and the mode columns are about it (the
mass file's inertia stays as it is). Each row is the one of a run file with that
place in its `X_cg` line (`sweep_cg.rs`).

A base run case that needs trim (`alpha -> CL`, `elevator -> Cm
pitchmom`) is trimmed at every point instead (T1553), as `volar trim`
trims it: a run-case variable or control that is a parameter is set
directly at the point's value, the other driven variables are trimmed,
and the CSV gains the columns `iterations` (the Newton steps) and
`trim(VARIABLE)` for each variable still trimmed (degrees, `pb/2V`, ...,
deflections, as the run file gives them). A point whose trim fails keeps
AVL's message in `error` (`Cannot trim.  Alpha too large. ...`).

A parameter of such a sweep may also be a trim target of the base case
(T1560): `CL`, `CY`, `Cl`, `Cm` or `Cn` (the run file's `CL`, `CY`, `Cl
roll mom`, `Cm pitchmom` and `Cn yaw  mom`). Each point then trims the
variable the base case drives to it to the point's value, as `volar trim
--cl` does for the lift coefficient:

```toml
[[parameter]]
path = "CL"
values = [0.3, 0.5]
```

Its CSV column is `target(CL)`, so that it can't be mistaken for the
output column `CL`. The `Cl` and `Cn` targets are the run file's: in
stability axes and with the signs AVL prints, while the output columns
`Cl` and `Cn` are about the geometry's axes (x aft, z up), so a target
`Cn` of 0.001 at a small angle of attack gives a `Cn` column of about
-0.001. The output columns `Cl_std`, `Cl_stab`, `Cn_std` and `Cn_stab` (T2595)
hold the moments as AVL's total forces listing prints them (`Cltot`,
`Cl'tot`, `Cntot` and `Cn'tot`); the `_stab` ones equal the targets. A
column that is none of them is refused with the one meant, by AVL's own
label (`CLtot`: did you mean `CL`?) or by a name a letter or two off
(T2930), and so are a column given to `--best`, `--first`, `--per`, `--sort`
or `--columns` and a variable given to `volar grid --vary` (T2931). A target is refused with its line when the base case
trims no variable to it, or when the sweep also sets that variable
directly (`alpha` beside `CL`). A control or design variable of the model
with such a name comes first.

Sensitivities of a trimmed sweep are those of the balanced airplane: see
[Sensitivities](#sensitivities).

On the sub sample (as the sampling examples above), run case 2 trims
alpha to CL = 0.2 and the elevator to Cm = 0; a rudder sweep keeps both
trims at every point:

```toml
[sweep]
model = "sub.avl"
run = "sub.run"
case = 2

[[parameter]]
path = "rudder"
values = [0, 3]

[output]
columns = ["CL", "Cm"]
```

CSV header: `rudder,CL,Cm,iterations,trim(alpha),trim(elevator),error`

Sweeping a variable the base case trims drops that trim, so the sweep
says so before solving (T2354): with `path = "alpha"` in place of the
rudder above, `volar sweep --dry-run` prints on stderr

```text
volar sweep: note: Run case 2 trims alpha; at each point the sweep sets alpha directly instead, so that trim is dropped.
```

and its `--json` lists it in `dropped_trims`. A real run and a
`--rerun-failed` run print the same note before solving (the rerun's
`--json` lists it in `dropped_trims` instead), `volar check FILE.toml`
prints it as `volar check: note: ...` (its `--json` lists `dropped_trims`
too), and the Python `volar.sweep_points` and `volar.check_sweep` dicts
carry the same `dropped_trims` list. The VS Code editor gives
the same words when hovering the parameter's path, in the Problems view
(as information), under the path on the form and in the Sweeps view's
tooltip.

A base run case without a line for a value that the `.avl` file gives
(`X_cg`, `Y_cg`, `Z_cg`, `Mach`, `CDo`) flies with 0 there, as in AVL. A run, a
dry run and `volar check FILE.toml` say so on stderr (T3323), unless the
sweep sets that value itself; their `--json` and the Python
`volar.sweep_points` and `volar.check_sweep` have it as `left_out`, with the
line and the message:

```text
bd.run:20: note: run case 3 has no X_cg line; AVL 3.52 takes 0 there, not the .avl file's 3.4
```

They also say when that case's center of gravity lies far outside the airplane,
as one in other units than the geometry does, by the coordinates that the sweep
does not set, and, for a sweep with mode columns, when no solid body has the
case's moments of inertia (T3940; `case_notes` of the JSON and of Python, a list).
Tests: `crates/volar-cli/tests/left_out_notes.rs` and `json_schema.rs`.

And they name surfaces of the model that meet at their ends, such as a wing's panels,
but stand in different components, so that AVL's vortex cores weaken what they do to
each other (T3969; `split_wings` of the JSON and of Python, and a mark on the `model`
line in VS Code). Test: `crates/volar-cli/tests/split_wings_notes.rs`.

And they say where the model's `Sref` or `Bref` is that of half the wing, or both
belong to other units than the model (T4058; `reference_doubts` in the same places).
Test: `crates/volar-cli/tests/json_schema.rs`.

`fast = true` (or `--fast`) changes nothing where every point goes through
AVL's trim loop and the sweep asks for no sensitivities, nor for mesh errors
over geometries (T3609, "Mesh errors" below). The trim loop is used when the
base run case trims, with section polars, and with an output column that needs
the loop: a mode column, `past_mcr`, a mesh error, a stall column, a column about one surface
or a derivative such as `Cnd(rudder)`. A run, a dry run and `volar check
FILE.toml` say so on stderr (T3406), and the `--json` of the last two and
Python's `volar.sweep_points` and `volar.check_sweep` have it as `idle_fast`:

```text
volar sweep: note: fast changes nothing here: run case 2 trims, so every point is trimmed exactly, and the sweep asks for no sensitivities
```

### Section polars and wave drag

With `polars` in `[sweep]` (T2992) every point is trimmed with section
polars' drag and moments in place of the `.avl` file's `CDCL`, as `volar trim
--polars FILE` trims one: `karman_tsien = true` is its `--karman-tsien` and
`wave_drag = KAPPA` its `--wave-drag` (docs/polars.md). A trimmed drag rise
is then one file:

```toml
[sweep]
model = "b737.avl"
polars = "b737-wing.polars"
wave_drag = 0.87

[[parameter]]
path = "Mach"
values = [0.70, 0.74, 0.78, 0.82]

[[parameter]]
path = "CL"
values = [0.5]

[output]
columns = ["CL", "CD", "Cm"]
```

CSV header: `Mach,target(CL),CL,CD,Cm,iterations,trim(alpha),trim(elevator),cdw,clamped,error`

Two columns come after the `trim(...)` ones: with a wave drag `cdw`, its share
of CD, and `clamped`, how many strips read their table past an edge (`volar
trim` names them). Each strip's Reynolds number comes from the base run case's
velocity and density and the strip's chord at that point, so a swept `Mach`
leaves it as it is; the run case needs a positive velocity. The mode columns
are `volar modes --polars`'. A base case that needs no trim goes through EXEC
too, and `fast` counts for the sensitivities alone.

`sensitivities` (T3413), and `volar sweep FILE --sensitivities`, take the
polars as well: the model edited to either side of each step is meshed, its
strips get their own Reynolds numbers, sweep angles and places between the
polar sections, and it is trimmed as `volar trim --polars` does (with
`fast` on the fast sides below, equal to rounding). A
drag sensitivity then holds the profile and wave drag as well as the induced
drag. A path the polars alone depend on (a chord, through the Reynolds
number) counts too. Tests: `crates/volar-cli/tests/sweep_polars.rs`.

### Where the stall starts

With section polars two more `[output]` columns tell how far the wing is from
stall at each point (T3667): `stall_margin`, the least stall margin of its
strips in degrees (negative past a section's largest lift), and
`stalled_strips`, how many strips are past theirs. Each point is trimmed (T3668)
and its strips are then put on their section polars by decambering, as `volar
solve --polars FILE --decamber` does for one state (docs/polars-method.md),
so the angle or the flap setting where the stall starts is where the margin
passes zero. Up to there the margin falls evenly with the angle and then it drops, so
between two rows `--summary CSV --first stall_margin=0 --between` carries on the
line through the last two before the stall, not one across the drop, and the sweep
editor's plot draws it that way (T3676, T3683, [an
example](cli-recipes.md#how-much-stall-margin-do-the-flaps-leave)):

```toml
[sweep]
model = "test.avl"
polars = "stall.polars"

[[parameter]]
path = "alpha"
values = [0, 6, 9, 10, 12]

[[parameter]]
path = "flap"
values = [0, 3]

[output]
columns = ["CL", "stall_margin", "stalled_strips"]
```

CSV header: `alpha,flap,CL,iterations,trim(elevator),clamped,stall_margin,stalled_strips,error`

They stand after `clamped` in the file's order and have no sensitivity
columns. Where a strip sees an angle that its polar doesn't reach, or the
solution isn't found, the two cells hold `NaN` and the rest of the row stays:
a note at the end of the run says how many rows have none and why the first has none (T4022), as
`volar solve --decamber` says it at that state. Polars that end soon after their
section's stall, as measured ones mostly do, leave such cells past the wing's.
`extend_polars = true` beside `polars` (T3674) carries them on to 90 degrees for
these columns, as `volar trim --decamber --extend-polars` does, and the
sweep's note says above which angle they are made up (`extended_polars` of `volar
check --json`, `volar sweep --dry-run --json` and Python's `volar.check_sweep` and
`volar.sweep_points`, T3679). The column `made_up_strips` (T3694) counts the strips
at each point that see such an angle: a sweep where it stays 0 never left the
polars' own ends, and its other stall columns owe nothing to the formulas. The drag and the moments of the other
columns still read the tables as they are. The side file may hold flap tables (`flap CONTROL,
DEG = FILE; ...`) with one of these columns; they count for the stall alone,
and without such a column a sweep refuses them. Where the sweep or its base run
case turns strips with a polar by a degree or more with a control that has no flap
table, those strips stall as the section as drawn does ([stall.md](stall.md#without-a-flap-table)),
and `volar sweep` and the checks say so (T3770; `no_flap_table` of their JSON). A
control that the base case trims is not named, as only the solve knows its value.
Both also warn of a polar whose lift or drag can't be a section's, and of polars
that roll and yaw a symmetric airplane (T3934; `polar_warnings`).
Test: `crates/volar-cli/tests/sweep_stall.rs`.

### Strips past their critical Mach number

The `[output]` column `past_mcr` (T2680) counts the strips past their
critical Mach number at each point, as `volar grid --critical-mach` counts
them: Korn's equation with each strip's lift coefficient, thickness ratio and
quarter-chord sweep at that point's geometry. `kappa` in `[output]` is the
technology factor, 0.87 (a conventional section) without it and 0.95 for a
supercritical one. A sweep over wing sweep or thickness at the cruise Mach
number then shows where drag rise starts. Every point goes through EXEC,
so the table also has the `iterations` column; `past_mcr` stands after the
`trim(...)` columns and has no sensitivity columns.

### Mesh errors

The `[output]` columns `CL_mesh_error` and `CDind_mesh_error` (T2828) hold
how far each point's lift and induced drag are from an endlessly fine mesh's:
`volar solve --convergence --json`'s `error` (docs/cli-json.md) at that
point's geometry and state. They show where in a sweep the vortex counts are
too coarse, such as at high wing sweep. Every point is solved again with twice
the vortices along the chord and the span, which takes several times the
first solve and its memory; the points of one geometry, Mach number and
reference point share that mesh's setup (T2829) and the sum of its velocities
(T3582), so eight angles of b737 take about half the time that they would one by one. A
point whose counts AVL can't double fails with `mesh error: ...` naming the
surface. They stand after `past_mcr` in the file's order, the table also has
the `iterations` column, and they have no sensitivity columns. With section
polars (T3414) the point's trimmed state is solved with them on the finer mesh
too, each of its strips with the polar of its own place, chord and sweep: they
count where the airplane turns, as a strip's drag then has a share in the lift.

With `fast` a sweep over geometries does not factor the finer mesh's matrix
again for each one (T3609): its solutions come from the factors of the part
that no geometry moves, kept from the first one, as the fast geometry sweep's
own do. The two columns then agree with the exact ones to rounding; the
points themselves are trimmed exactly, so every other column is the same to the
last bit. A sweep that moves more than half of the vortices, or has fewer than
two geometries for each thread, factors each one all the same.

### A tail's downwash

The `[output]` column `downwash(SURFACE)` (T3259), such as `downwash(Stab)`,
holds the flow that the surface gets from the other surfaces and the bodies at
each point: the average angle over its chord and by strip area, in degrees
along its own normal, so a wing's downwash on a tail is negative. It is the
sum of what `volar solve --elements=normalwash` lists for the surface, without
its rows of the flight speed, the controls and the surface itself. Two points
of an `alpha` sweep give the downwash slope. A name that no surface has, or
that two have, is refused on its line, and a surface's `YDUPLICATE` image
counts with it. The columns stand after the mesh errors, the table also has
the `iterations` column, and they have no sensitivity columns. Tests:
`crates/volar-cli/tests/sweep_downwash.rs`.

### What a wing's spar carries

The `[output]` columns `shear(SURFACE)` and `bending(SURFACE)` (T3961), such as
`bending(Wing)`, hold the largest shear and the largest bending moment along
the surface's span at each point: of the numbers that `volar shear` lists for
the surface and its `YDUPLICATE` image, the one of the largest size. Its sign is
positive for a load upward on either half, where AVL's listing gives the moments
of a left half the other sign. A wing's largest moment is at its root in most
cases. A wing that the file has as two surfaces, an inner and an outer one, has
a curve for each, and the inner one's leaves out what the outer one hands over
at the joint, as AVL's does (`volar shear` tells it in a note). The numbers are
`Vz/(q*Sref)` and `Mx/(q*Bref*Sref)`, as AVL's `VM` command has them: times the
dynamic pressure `q`, `Sref` and, for the moment, `Bref`, they are a force and
a moment. A sweep that changes `Sref` or `Bref` therefore needs those factors
before its rows compare. Only the air's load is counted: the weight of the wing
and its fuel, which relieves the spar, is not. With `load_factor = 2.5` in
`[sweep]` the rows show what each design costs the spar at 2.5 g. A name that
no surface has, or that two have, is refused on its line, and the two columns
have no sensitivity columns. Tests: `crates/volar-cli/tests/sweep_bending.rs`.

### The other stability derivatives

Beside `CLa`, `CYb`, `Clp`, `Cmq`, `Cnr` and `Cma`, the `[output]` columns may
ask for any other stability derivative (T3280), such as `Cnb` and `Clb`: `CL`,
`CY`, `CD`, `Cl`, `Cm` or `Cn` by `a`, `b`, `p`, `q` or `r`, as the `ST`
listing and `volar derivs --json` give them. Unlike the six they have no
sensitivity columns, stand with the columns of one surface (below), and the
table also has the `iterations` column. Tests:
`crates/volar-cli/tests/sweep_part_columns.rs`.

### The neutral point and the static margin

`neutral_point` and `static_margin` (T3312) are `[output]` columns too, under
the names of `volar derivs --json`: the x of the neutral point (`Xnp`), and
how far the point's center of gravity (`X_cg`, or `Xref` without a run file)
is ahead of it, over `Cref`; the margin is negative where the airplane is
unstable in pitch. Both are NaN where there is no lift slope. They stand with
the derivatives above and have no sensitivity columns either. With the summary
of a table ([cli.md](cli.md)), `--first static_margin=0.1 --between` finds
where the center of gravity must be for a margin of 10 % of the chord. Tests:
`crates/volar-cli/tests/sweep_balance_columns.rs`.

### One g more in a pull-up

The `[output]` columns `per_g(CONTROL)`, `maneuver_point` and `maneuver_margin`
(T3944) hold what `volar derivs --per-g` gives at each point: how many degrees
the control turns for one g more in a pull-up, such as `per_g(elevator)`, the x
of the center of gravity at which that is zero, and how far the point's own is
ahead of it, over `Cref`. They take the speed, mass, gravity and density of the
base run case (the last three from the mass file where the run case has none)
with the `Sref` and `Cref` of the point's geometry. A run case without a speed,
and a model without a run file, are refused on the column's line before any
point is solved; `volar check` and the editor say the same. `per_g` is NaN for a
control that turns next to no pitching moment (a margin of one `Cref` would take
more than 1000 degrees of it), the other two without a lift slope. None
of them has sensitivity columns. Tests: `crates/volar-cli/tests/sweep_per_g.rs`.

### Every point in a pull-up

`load_factor = N` in `[sweep]` (T3959) flies every point as `volar trim
--load-factor=N` flies the base run case: a pull-up from level flight at the run
case's speed, wings level, with the lift at N times the weight (below 1 a
push-over). The lift coefficient and the pitch rate, (N - 1) g / V, come from the
`Sref` and `Cref` of each point's geometry, so a larger wing needs a smaller
coefficient for the same load:

```toml
[sweep]
model = "b737.avl"
load_factor = 2.5

[[parameter]]
path = "Sref"
values = [1100, 1260, 1400]

[output]
columns = ["CL", "CDff"]
```

CSV header: `Sref,CL,CDff,iterations,trim(alpha),trim(elevator),error`

Here `CL` times `Sref` is the same in every row, and so is the angle of attack.
The controls stay as the run case has them: an elevator that it trims to zero
pitching moment is trimmed so at the load factor.

Refused before any point is solved, by `volar check` and the editor too: a run
case without a speed, mass, gravity or density (the last three may come from the
mass file) and a model without a run file, on the line of `load_factor`; the
paths `alpha`, `CL` and `qc2V`, which it sets; the sensitivities to `Sref` and
`Cref`, since a sensitivity holds the lift coefficient and the pitch rate; and
the mode columns, whose modes are those of a steady flight. Tests:
`crates/volar-cli/tests/sweep_load_factor.rs`.

### One surface's part of a derivative

The `[output]` column `DERIVATIVE(SURFACE)` (T3277), such as `Cma(Stab)` or
`Cnb(Fin)`, holds what the surface (with its `YDUPLICATE` image) or body adds
to the derivative at each point, as `volar derivs --by-surface` lists it: any
of `CL`, `CY`, `CD`, `Cl`, `Cm` and `Cn` by `a`, `b`, `p`, `q` or `r`, in the
`ST` listing's axes and signs. A sweep over a fin's height then shows what the
fin gives and what the fuselage takes. The parts of one derivative add up to
the whole airplane's (without the header's `CDp`). A name that no surface or
body has, or that two have, and a `NOLOAD` surface are refused on their line.
The columns stand with the `downwash(...)` ones, in the file's order. Tests:
`crates/volar-cli/tests/sweep_part_columns.rs`.

### The power of a control

The `[output]` column `DERIVATIVE(CONTROL)` (T3300), such as `Cnd(rudder)` or
`Cmd(elevator)`, holds the derivative by the control's deflection at each
point: `CLd`, `CYd`, `CDd`, `Cld`, `Cmd` or `Cnd` of a `CONTROL` name of the
model, per degree at a gain of 1. The `ST` listing has them by number (`Cnd05`),
`volar derivs --json` by name. A sweep over a tail's size then shows its
elevator's power beside `Cma`. A name that no control has is refused on its
line. The columns stand with those of one surface, in the file's order. Tests:
`crates/volar-cli/tests/sweep_control_columns.rs`.

### Mode columns

The `[output]` columns may also ask for each point's eigenmodes (T1554,
plan B5a): `MODE.QUANTITY`, MODE one of `short_period`, `phugoid`,
`dutch_roll`, `roll`, `spiral`, `roll_spiral` and QUANTITY one of `re` and `im` (the
eigenvalue, 1/s), `zeta` (damping ratio), `wn` (natural frequency,
rad/s) and `cond` (T1888: the eigenvalue's condition number, as
`volar modes --json --conditions` gives it; a large value means the
eigenvalue moves a lot for a small change of the system). A short period or
a Dutch roll that no longer oscillates is two real roots `a` and `b`: its
`wn` and `zeta` are those of the two as one motion (T3371), `sqrt(a b)` and
`-(a + b) / (2 sqrt(a b))`, so that a column runs on without a jump where
the oscillation ends (`NaN` when one of the two grows), and its other
columns are the more negative root's. Where two oscillations of a point go by one
name, as in a steady sideslip or a banked turn
([dynamics.md](dynamics.md#names-in-a-banked-turn)), the columns are the one's that
the closed form is nearest to, which `volar modes` names too (T3796): on
vanilla over `beta` from 0 to 20 degrees `dutch_roll.wn` goes from 1.091 to 0.993
rad/s, though from 8 degrees on the phugoid at 0.24 is named Dutch roll as well and
`phugoid.wn` is `NaN`. A level column stays the worst of the modes with its
name. Test: `crates/volar-cli/tests/sweep_two_of_a_name.rs`. Two
handling-qualities columns come from the same system (T1283): `n_alpha`,
the load factor per angle of attack in level flight (`CL_alpha / CL`, g
per radian), and `cap`, the control anticipation parameter
`short_period.wn^2 / n_alpha` (rad/s^2 per g; `NaN` without a short
period; T2754: with an overdamped one `cap` is `NaN` and the level 4 when one of the two
grows, and 0 and 4 when one is zero) behind MIL-F-8785C's short-period
frequency limits. A third,
`sp_level` (T1905), is the short period's MIL-F-8785C level for the
flight phase category and aircraft class `[output]` names as
`hq_category` (`"A"`, `"B"` or `"C"`) and `hq_class` (`"I"`, `"IIL"`,
`"IIC"`, `"III"` or `"IV"`), both or neither, as `volar modes --levels
CAT,CLASS` takes them: the worse of its damping level and its CAP
frequency level (`volar modes --json --levels`'s `pair_level`), written
as 1, 2 or 3, and 4 for worse than Level 3 (`NaN` without a short
period). Three more are the Dutch roll's (T2733): `dutch_roll.phi_beta`,
its roll-to-sideslip ratio |phi/beta| (`volar modes --json --levels`'s
`roll_sideslip`), `dutch_roll.omega2_phi_beta` (T2741), that ratio times
the natural frequency squared, and `dutch_roll_level`, its level written
the same way, with the limits the second raises where it is over 20
([dynamics.md](dynamics.md)). `phugoid_level`, `roll_level` (judged by
the roll mode's time constant) and `spiral_level` (by its time to double)
are the other named modes' levels (T2750), each the worst of the modes
with that name (a phugoid split into two real roots has two, one of them
often growing) and `NaN` in a row where no mode has it. A Dutch roll that no
longer oscillates is two real roots too (T3364): `dutch_roll_level` is the
worse of theirs. Where the roll mode
and the spiral have joined into one slow oscillation (T3048, `volar modes`
names it "roll-spiral"), the `roll.*` and `spiral.*` columns and both levels
are `NaN` and the pair is in the `roll_spiral.*` columns and
`roll_spiral_level` (T3162), which are `NaN` everywhere else; the
`dutch_roll.*` columns are the real Dutch roll's.

The short period's columns, `sp_level` and `cap` rest on the neutral point,
which the vortex cores of a wing's wake can move where they reach the tail.
With one of these columns `volar sweep` solves its first point again with
cores and without them, and says on stderr where they move that point's
neutral point by 2 % of `Cref` or more (T3766), as `volar modes` does for its
run case; not with `-q` or `--json`. AVL's `vanilla.avl` is such a model (8.5 %
at 1 degree). Tests: `crates/volar-cli/tests/sweep_cores_note.rs`.

`margin(DERIVATIVE)` (T3155) says how near a point is to a mode that turns
unstable: `margin(Cm_q)` is how many times its value the pitch damping has
left where that happens as it shrinks to nothing, so that 0.7 means it can lose
30 % and a number next to 1 means hardly any. The 36 derivatives are those of
`volar modes --margins`, each force and moment coefficient in body axes by the
velocities `u`, `v`, `w` and the rates `p`, `q`, `r` (`CX_u` to `Cn_r`), and
the number is that of `volar modes --cg X --margins 1,0` there. It is `NaN` where no mode
turns unstable on the way: the airplane doesn't need this derivative, or is
unstable already. Plane's pitch damping can go to 0.70 times its value with the
center of gravity at 0, to 0.41 times at 0.4 and to 0.16 times at 0.46, and
behind the neutral point, at 0.5, the airplane is unstable with all of it. The column can't go with
`approximate` or `rate_terms`. Tests: `crates/volar-cli/tests/sweep_margins.rs`.

A level column without the two keys is
refused before any point runs:

```toml
[output]
columns = ["CL", "short_period.zeta", "short_period.wn", "dutch_roll.zeta"]
```

```toml
[output]
columns = ["CL", "cap", "sp_level"]
hq_category = "A"
hq_class = "IIL"
```

Three more keys build every point's system as `volar modes` does with the
option of the same name (T1603), for all the mode columns: `approximate`
(Etkin's approximate expressions, `--approximate`), `rate_terms` (the
alpha-dot and beta-dot terms, `--rate-terms`) and `lag` (how those take
the wake lag, `--lag`: `"x"`, the default, or `"along"` the freestream).
Without them the full system is used, as before:

```toml
[output]
columns = ["short_period.zeta", "dutch_roll.zeta"]
rate_terms = true
lag = "along"
```

Without `rate_terms = true` a lag is refused; the editor's quick fixes on the
line write it, or take the lag out (T2699).

A model whose surfaces all share one `COMPONENT` (b737) has no wake lag for
the rate terms; `lag_pairs` names the surfaces that lag instead (T2764, as
`--lag-pairs`; `volar check b737.avl` says which to name):

```toml
[output]
columns = ["short_period.zeta", "dutch_roll.zeta"]
rate_terms = true
lag_pairs = ["Wing:Stab", "Wing:Fin"]
```

Without `lag_pairs` on such a model, `volar sweep`, its `--dry-run` and
`volar check FILE.toml` say so once on stderr (T2765; not with `--quiet`),
and the VS Code editor marks the `rate_terms` line:

```text
volar sweep: note: all 11 surfaces of the model share COMPONENT 1, so rate_terms finds no wake lag between them; add lag_pairs = ["Wing:Stab", "Wing:Fin"]
```

With a `lag` key, which can't stand beside `lag_pairs`, it says to give them in
its place. The editor's quick fix on the line writes them (T2770).

The `--json` of the dry run, of `volar check FILE.toml` and of a rerun hold it
as `no_wake_lag` (T2766), and so do the dicts of the Python `volar.sweep_points`
and `volar.check_sweep`.

Every point then goes through EXEC as `volar modes` takes a run file
holding that case alone (also when the base case needs no trim): OPER's
`X` (the trim above, which gives the other columns), MODE's own EXEC
from the state `X` left, and the system built with the run case's
velocity, density, mass and inertia in the mass file's units. The
modes are listed and named as `volar modes --json` lists them; a mode's
cells come from the first of its name with a non-negative imaginary
part, and are `NaN` when the point has no mode of that name. The mode
columns follow the `iterations` and `trim(...)` columns, in the order
asked. A sweep without a mass file is refused with the column's line
("mode column `roll.re` needs a mass file (the system's mass and
inertia)"), and so is one whose run case has no velocity, mass, `Ixx`, `Iyy`
or `Izz` above zero (T3941), since no path of a sweep sets one of them and every
point would fail: "mode column `roll.re`: run case 1 of plane.run has no mass
above zero; plane.mass gives mass, which AVL's `MSET 0` writes into the run
cases". `volar check` and the editor say the same. A point
that fails (its trim, solve or system) leaves its mode cells empty, like
its other value cells, with the reason in `error` (T1897): `NaN` only
means the point solved and has no mode of that name. An eigenvalue of zero,
or as good as zero (below 1e-5 of the speed over the span, 1/s), counts as
none, as in AVL's own list: a spiral that is neutral at one point of a sweep
has `NaN` there, so the summary, `--best` and the plot in VS Code leave that
row out. Tests:
`crates/volar-cli/tests/sweep_modes.rs` (every row of plane and b737
sweeps equals `volar modes --json` of an edited run file to 1e-12).

b737 (beside its mass and run files, as the first example) at two
angles of attack, each point trimmed in the elevator:

```toml
[sweep]
model = "b737.avl"
mass = "b737.mass"
run = "b737.run"
case = 1

[[parameter]]
path = "alpha"
values = [2, 4]

[output]
columns = ["CL", "short_period.zeta", "short_period.wn", "dutch_roll.zeta"]
```

CSV header: `alpha,CL,iterations,trim(elevator),short_period.zeta,short_period.wn,dutch_roll.zeta,error`

bd's run case 4 (a 30 degree bank, trimmed in alpha, elevator and
rudder) has no mode named spiral: in the bank the longitudinal and
lateral motions couple, and `volar modes` names its slow real root a
phugoid root. Both points' `spiral.re` cells are then `NaN` while
`roll.re` has numbers (T1901). The summary counts
them: its `spiral.re` line reads `no values; 2 rows NaN`.

```toml
[sweep]
model = "bd.avl"
case = 4

[[parameter]]
path = "beta"
values = [0, 1]

[output]
columns = ["CL", "spiral.re", "roll.re"]
```

CSV header: `beta,CL,iterations,trim(alpha),trim(elevator),trim(rudder),spiral.re,roll.re,error`

## Model paths

A parameter can also name a number of the `.avl` file itself
(`volar_io::avl::bind`, T796): `volar_io::avl::set_model_value(avl, path,
value)` sets it in a parsed file as editing that number by hand would
(`write_avl` then gives the hand-edited file), and `model_value` reads
it. The paths, with names as written in the file:

| Path | Keys |
|---|---|
| `KEY` | `Mach`, `Sref`, `Cref`, `Bref`, `Xref`, `Yref`, `Zref`, `Zsym` (only with a nonzero `iZsym`), `CDp` (only with a CDp line) |
| `SURFACE.KEY` | `angle`, `cspace`, `ydup` (only with `YDUPLICATE`), `scale_x`, `scale_y`, `scale_z`, `translate_x`, `translate_y`, `translate_z` |
| `SURFACE.sectionK.KEY` | `xle`, `yle`, `zle`, `chord`, `ainc`, `claf` (only with a CLAF line); K from 1 in file order |
| `SURFACE.sectionK.CONTROL.KEY` | `gain`, `xhinge`, `hinge_x`, `hinge_y`, `hinge_z`, `sgndup` (that section's own `CONTROL` line) |
| `BODY.KEY` | `ydup` (only with `YDUPLICATE`), `scale_x`, `scale_y`, `scale_z`, `translate_x`, `translate_y`, `translate_z` |

For example `WING.section2.chord`, `STAB.translate_x` or
`Fuse pod.translate_x` (names may hold blanks and dots). A path two
blocks' names can start is refused as ambiguous; every refusal names the
path and what is wrong, and what was meant by a name in another case or a
letter or two off (`WINK.angle`: did you mean `WING`?), by a key or a
section written so (`angel`, `Section2.chrod`, `sec2.chord`) or by an
everyday word for a key (`twist` for `ainc`, `hinge` for `xhinge`).
`is_model_path` tells a model path (a header key or anything with a dot) from a run-case, control or design name, and
`volar_io::avl::key_meaning(path)` (T2278) says what the path's key sets
(`ainc`: the section's incidence angle, in degrees, and so on); the
editor's hover on a model path's `values` line shows it with the model
file's own value (T2277). Tests: `crates/volar-io/tests/avl_bind.rs`
(tests/data/sweepbind holds the hand-edited files).

`volar_aero::sweep::run_sweep_file` (through
`sweep_file_csv_models_with`, T798) sweeps the geometry with them: a
parameter that is not a run-case, control or design name but a model
path edits the `.avl` file. The points are grouped by their model values;
each group's edited file is meshed once and its states solved as before,
the groups in parallel. Each row equals the run-case sweep of that
group's edited file bit for bit. `Mach` stays the run case's Mach number
(run-case names come first). Beside a run file `Xref`, `Yref`, `Zref` and
`CDp` would change nothing, since AVL takes the run case's own `X_cg`, `Y_cg`,
`Z_cg` and `CDo`: such a sweep is refused with the name to sweep instead.
Without a run file each point takes the edited header's (`sweep_header.rs`). A geometry that can't be built
gives its rows the error `geometry: <message>` on one line. Tests:
`crates/volar-aero/tests/sweep_geometry.rs`.

The sweep-file and run-case binding tests are `crates/volar-io/tests/sweep_file.rs`,
`crates/volar-io/tests/sweep_points.rs` and
`crates/volar-aero/tests/sweep_bind.rs`.

## Derived values

A `[[derived]]` table (T1551, plan B4c) sets a model path from the
parameters at every point, after the parameters are set, so a taper
sweep can keep the tip chord at a fraction of the root chord:

```toml
[[parameter]]
path = "WING.section1.chord"
values = [0.9, 1.1, 1.37]

[[derived]]
path = "WING.section2.chord"
expr = "0.45 * WING.section1.chord + 0.02"
```

`expr` holds numbers, the sweep's parameter paths (matched as written,
the longest first), `+ - * /`, unary minus and parentheses, with the
usual precedence (`volar_io::sweep::Expr`). The path must be a model
path: a run-case, control or design name is refused, so is a path the
file has no value for, a path that is also a parameter or is derived
twice, and an expression that does not parse (with its column, and
the parameter meant by a name in another case or a letter or two off,
T2930). Where the model beside the file has the value that the expression
names, but not the parameter it is a letter or two off, the parameter is
the wrong one: its table's line is refused, in the words the parameter has
without the expression (T2947, `volar_io::sweep::parse_sweep_beside`), and
the editor's quick fix gives the parameter the expression's name. A point
whose expression divides by zero stops the sweep with the
`[[derived]]` line, before the model is built (T1936,
`SweepFile::derived_error`; `--dry-run` refuses it too). Each derived value is set with `set_model_value`
exactly as a parameter would be, so a derived chord gives the rows a
zip sweep over the same values by hand gives, bit for bit, and has its
own CSV column after the parameters' (T1602), named by its path, so the
table shows the tip chord each row used. Derived values work in plain and trimmed sweeps.
Tests: `crates/volar-io/tests/sweep_derived.rs`,
`crates/volar-aero/tests/sweep_derived.rs`,
`crates/volar-cli/tests/sweep_cmd.rs` and `crates/volar-lsp/tests/sweep.rs`.

On the sub sample (as the sampling examples above), a span sweep that
keeps the reference area at 0.05 times the span gives the rows of a zip
sweep over `Bref` and `Sref` by hand, bit for bit (test:
`crates/volar-aero/tests/sweep_doc_example.rs`):

```toml
[sweep]
model = "sub.avl"
run = "sub.run"
case = 1

[[parameter]]
path = "Bref"
values = [4, 5, 6]

[[derived]]
path = "Sref"
expr = "0.05 * Bref"

[output]
columns = ["CL", "Cn"]
```

CSV header: `Bref,Sref,CL,Cn,error`

## Sensitivities

`volar_aero::geomsens::sensitivities` (T802, plan B6a) gives the
derivative of every output column (`OUTPUTS`, then `DERIVATIVES`) with
respect to model paths by central differences: the `.avl` file edited to
`x + h` and `x - h` (`set_model_value`), each meshed and solved at the
same state, divided by the exact difference of the two values. The step
is the caller's, or `default_step(x) = 1e-4 max(|x|, 1)`; the paths run in
parallel and equal a serial run bit for bit. A path that names no value,
or a step that is not positive, is refused; a side whose geometry or
solve fails gives that path its message. A step of `Mach` below 0 counts as
the one above (T3262: the loads depend on its square), so the derivative at
Mach 0 is 0. `geomsens::outputs` is the
single evaluation behind it. Tests: `crates/volar-aero/tests/geomsens.rs`
(the 1/Sref scaling analytically, and a Richardson-extrapolated fine
reference on plane to 1e-6).

`geomsens::estimated_sensitivities` (T803, plan B6b) adds step-size
control and an error bound per column: central differences at `2h` and
`h` give `D(h)` and Richardson's estimate `|D(2h) - D(h)| / 3`, plus a
rounding term `4 eps max|f| / h`; the step is halved (at most
`MAX_HALVINGS` times) until every column's bound is within `tol` of its
scale, keeping the best step tried. On the analytic cases (`Sref` for
every column, `Cref` for Cm, CL, CD and CY) the bound holds the true
error for coarse and fine steps and tolerances (`geomsens.rs`).

When the base case trims (alpha to a CL, the elevator to a zero pitching
moment), a sensitivity at the fixed state leaves the airplane out of
balance. `geomsens::trimmed_sensitivities` (T1557) trims each side again
to the run case's constraints, as `volar trim` does, so the derivatives
are those of the balanced airplane: the drag at the same CL, and (after
the outputs, `trimmed_columns` names them) the trimmed alpha and
deflections themselves. A tolerance adds the step control and bounds
above. Tests: `geomsens.rs` (the balance holds, and the chain rule through
alpha and the elevator) and `crates/volar-cli/tests/trimmed_sensitivities.rs`
(the difference of two `volar trim --json` runs on edited files).

With `fast` (T3386) the three functions take the sides of a dimension that
moves at most half of the vortices (a section's chord, a tail's place) from
the factors of the unedited model's matrix, as `Prepared::with_moved_fast`
does, instead of factoring each side's own; a path's later sides also change
the matrices of the one before instead of copying the model's, and all
right-hand sides are solved together. The numbers
equal the exact ones to rounding, which the stated bounds hold; without
`fast` they are bit for bit those of a new setup. Tests:
`crates/volar-aero/tests/geomsens_fast.rs` (every shape dimension of
vanilla, bd and supra, and bd trimmed).

The `[output]` key `sensitivities` (T804, plan B6c) lists model paths;
the CSV then has, after the output columns, a column `d(COLUMN)/d(PATH)`
for each path and each output column, path by path. Each cell is
`geomsens::sensitivities` (the default step) of that row's edited file at
that row's state; a failed row leaves them empty.
`read_sweep_file_csv` reads them back as outputs, and
`sweep::sensitivity_column` names them. They need the model's folder, so
`sweep_file_csv` refuses them; `run_sweep_file` and `volar sweep` take
them (`crates/volar-aero/tests/sweep_sensitivity_columns.rs`,
tests/data/sweepsens). Points that differ only in the run case (angles, rates,
deflections) cost little more than one: they share the matrices of each path's
two sides (T1611).

When the base case trims, each side is trimmed again (T2602,
`geomsens::trimmed_sensitivities`), so a column's derivative is that of
the balanced airplane, and the trimmed variables get columns of their own,
`d(trim(alpha))/d(PATH)`, after the last ones and before `error`
(`crates/volar-aero/tests/sweep_trimmed.rs`). With `wave_drag` each path also
has `d(cdw)/d(PATH)` behind them (T3615), the wave drag's part of its
`d(CD)/d(PATH)`: how much of the drag's change with sweepback or thickness
comes from the wave drag alone. The points themselves are
always trimmed exactly; the sweep's `fast` gives the sensitivities (and the
mesh errors of moved geometries, T3609) alone the
fast sides (T3395). The points of one geometry, Mach number and reference point
share the sides' matrices here too (T3601).

Two more keys choose the steps (T1559). `sensitivity_steps` lists one
positive step per path, in the paths' order and units, instead of the
default. `sensitivity_tol` turns on the step control above: every step is
halved until each error bound is within that fraction of its output, and
each path gets one more column, `error(PATH)`, after its `d(...)/d(PATH)`
ones (`sweep::sensitivity_error_column`). It is the largest bound of the
path as such a fraction, over all outputs and not only the printed ones,
so a value above the tolerance says that the halvings ran out and the best
step was kept. With both keys the steps are where the halving starts:

```toml
[output]
columns = ["CL", "CD"]
sensitivities = ["WING.section2.chord", "STAB.angle"]
sensitivity_steps = [0.01, 0.5]
sensitivity_tol = 1e-5
```

Without a sweep, `volar sweep FILE --sensitivities PATH,...` (T1558,
`sweep::base_sensitivities`) prints them at the file's base run case as the
run file has it: the sweep file's parameters, `[[derived]]` values and
output columns are left out. Each path is a row with its value and step,
then for every column its derivative and error bound, `d(CL)` and
`bound(CL)`: `estimated_sensitivities` to the tolerance `--tol` (without
it the file's `sensitivity_tol`, or 1e-6), or `trimmed_sensitivities` when
the case trims. Both take the fast sides above, equal to the exact ones to
rounding, unless `--exact` or `fast = false` in the file asks for every side
solved anew (T3387; `--fast` overrides the file, and `--json` says which in
`fast`). A path that the file lists with a step in
`sensitivity_steps` starts from that step (T2607). A path whose
sides can't be solved keeps its row, with the reason in `error`, and the
command's exit code is 1
(`crates/volar-cli/tests/sweep_sensitivities.rs`). `--sensitivities all`
takes every model path of the `.avl` file (T2609), the reference values and
the vortex spacings too, whose derivatives say nothing about the airplane's
shape; `--sensitivities shape` (T2642) leaves those out, with the lift-curve
factors `claf`, the control gains and their image signs. The header's `Mach`,
`Xref`, `Yref`, `Zref` and `CDp` move the case's own Mach number, center of
gravity and drag (T3244,
`crates/volar-aero/tests/sensitivity_header.rs`). A run case of a run file
holds its own of them, which AVL takes instead, so there the sweep file's
`sensitivities` and `--sensitivities` refuse them and `all` leaves them out.
`--columns CL,CD` prints only those outputs. `--sort CD` puts the
path first whose value, changed by the same fraction, changes CD most (the
size of the derivative times the value; a path at zero, then one that
failed, come last), and `--top 5` prints only the first five (T2613).
`--doubled` (T3398) puts beside each `d(CL)` and `bound(CL)` the same two at
twice the model's vortex counts, `doubled(CL)` and `doubled_bound(CL)`
(`sweep::doubled_sensitivities`, bit for bit a file's with twice the
counts). The bounds only say how well the difference stands for the
derivative of the mesh at hand; where the two derivatives differ much, the
number is the mesh's, not the airplane's. On AVL's b737 the fin's place along
the fuselage changes CYb by -0.0033 per foot at the file's counts and by
+0.0500 at twice them: not even its sign can be used. A note on stderr (T3415,
not with `-q` or `--json`) counts the table's numbers that change sign and the
others that move by over a tenth; a number within its bound counts as 0. The
JSON has the counts as `mesh_decides` (T3423). A surface that AVL
would not build at twice its counts (more than 25 vortices along the chord,
or 250 strips) is refused; a lattice of 4000 vortices or more solves its
paths one after another, because each setup takes gigabytes (b737's 6020
vortices: 30 s a path and 6 GB).
`--json` prints the table as one JSON object (docs/cli-json.md).

On the sub sample (as the sampling examples above), CL and Cn with their
derivatives with respect to the reference area at two angles of attack:

```toml
[sweep]
model = "sub.avl"
run = "sub.run"
case = 1

[[parameter]]
path = "alpha"
values = [2, 4]

[output]
columns = ["CL", "Cn"]
sensitivities = ["Sref"]
```

CSV header: `alpha,CL,Cn,d(CL)/d(Sref),d(Cn)/d(Sref),error`. A
coefficient is a force over `q Sref`, so its derivative with respect to
`Sref` is the coefficient over `-Sref`: on row 1 (alpha 2 degrees),
d(CL)/d(Sref) = -0.381562 (Sref = 0.25; test:
`crates/volar-aero/tests/sweep_doc_example.rs`).

## In the editor

The VS Code extension ([editors/vscode/README.md](../editors/vscode/README.md))
helps write sweep files in its text editor:

- **Hovers** say what a key, table, value, file name, column or
  handling-qualities category and class means.
- **Completion** offers the keys a table may still take, parameter and
  model paths, columns, samplings, categories and classes, and the model,
  mass, run and CSV files beside the sweep file.
- **Quick fixes** change a misspelt key, table, path, column or file name
  to the nearest one, add a missing mass file, levels or the
  `lag_pairs` of a model without a wake lag, and remove Mach values the solve
  refuses.
- **Hints** count the sweep's points and each parameter's values, and show
  each derived value at the first point; the `model` and `case` lines show
  the model's and run case's titles, and the `mass` and `run` lines count
  the mass items and run cases of their files, and the `csv` line the rows
  of a written output file.
- **Outline, folding and links**: the Outline view lists the tables, each
  table folds, and the file names open their files with Ctrl+click.

Errors and warnings are the ones `volar sweep` and `volar check` give, on
the lines they concern.
