# Section polars

VOLAR can take each section's profile drag and pitching moment from
measured or computed polars (for example XFOIL's) instead of AVL's
`CDCL` three-point drag curve. This is VOLAR's own feature (improvement
plan P1-P7). Nothing changes unless you ask for it: without polars every
solve and trim is AVL's, bit for bit.
The same polars can also make the wing stall:
[decambering.md](decambering.md).

## The two file formats (`volar_io::polar`)

**XFOIL polar files** (XFOIL's `PACC` save files). `read_xfoil_polar`
reads one into an `XfoilPolar`: the header (`Calculated polar for:`, the
Mach / Re / Ncrit line), the column line and one row per point. The
columns in `REQUIRED_COLUMNS` (`alpha`, `CL`, `CD`, `CM`, any case) must be
there; extra columns are kept. Alpha must increase strictly. `#` lines and
blank lines are skipped. `write_xfoil_polar` writes XFOIL's layout back,
each column with `column_format`'s width and decimals, so a file XFOIL
wrote reads and writes back byte for byte. Errors are `PolarError`, with
the line number.

`XfoilPolar::alpha_range` gives the first and last alpha, and
`XfoilPolar::at_alpha` gives a `PolarPoint` (CL, CD, CM) linear in alpha
between rows, or `OutsidePolar` past the ends. `XfoilPolar::to_set` turns a
polar into a `PolarSet` (its Reynolds and Mach numbers from the header),
or gives `ToSetError` when the header lacks them. `XfoilPolar::column`
and `XfoilPolar::values` reach a column by name.

**Polar CSV files**, VOLAR's own: a header naming `CSV_COLUMNS`
(`re,mach,alpha,cl,cd,cm`, any case and order, other columns ignored),
then one row per point. Rows of one Reynolds and Mach number form one
`PolarSet`, with alpha increasing in file order:

```text
re,mach,alpha,cl,cd,cm
5e5,0,-4,-0.30,0.011,-0.020
5e5,0,8,0.90,0.016,-0.050
2e6,0,-4,-0.32,0.008,-0.025
2e6,0,8,0.95,0.012,-0.055
```

`read_polar_csv` reads it (errors: `PolarCsvError`, with the line) and
`write_polar_csv` writes sets back so that they read back exactly.
To make such a CSV from XFOIL or NeuralFoil runs, use
`tools/polars/xfoil_to_csv.py` (outside the solver; its README gives the
commands and the tools' licences). Its sample output,
`tests/data/polars-xfoil/naca2412.csv`, reads into the same sets as the two
XFOIL files it came from.
`PolarSet::at_alpha` looks a set up in alpha, and `lookup` looks a list of
sets up at a Reynolds number and alpha (linear in log Re between the two
sets around it), with `LookupError` when it has no answer. `lookup_mach`
works at any Mach number between the sets' own (linear in Mach between
the two nearest), with `MachLookupError` naming the Mach number whose
lookup failed.

`PolarSet::extended` carries a polar on from its last row past stall to 90
degrees with Viterna and Corrigan's formulas (`volar_io::polar_extend`):
`cl = cd_max/2 sin 2a + A cos^2 a / sin a` and `cd = cd_max sin^2 a + B cos a`,
where `A` and `B` make both meet that row. `cd_max` is the drag at 90
degrees, 2 for a long flat plate (`PLATE_CD`): the lattice already counts the
wing's span. The moment is VOLAR's own guess: the force across the chord
moves evenly from where the last row has it to half chord. The table's own
rows stay as they are, and an end that has not stalled is left alone.

## Which section uses which polar: the side file

A case's polars live in `<name>.polars` beside its `.avl` file, one line
per section that has a polar:

```text
# surface, section (from 1), polar CSV (relative to this file)
Wing, 1, root.csv
Wing, 2, root.csv
Wing, 3, tip.csv
```

`volar_aero::polar::read_side_file` reads it into `SpanPolars` (the tables,
and per surface and section the table it uses); `case_polars` finds and
reads the side file of a loaded case, or gives `None` when there is none.
A line may also name an XFOIL polar file instead of a CSV (a file whose
first line that is not a comment has no comma); it becomes a one-set
table through `XfoilPolar::to_set`. Several files may be listed for one
section, separated by `;` (`Wing, 1, re3e5.pol; re1e6.pol`), to combine
XFOIL runs at several Reynolds numbers into one table; two polars of the
same Reynolds and Mach number are refused. Errors are `SideFileError` (the line, `SideFileError::line`, and what is wrong: an unknown
surface, a section number out of range, a section named twice, a CSV that
could not be read) and `CasePolarsError`, which names the side file.

`write_side_file` writes `SpanPolars` back as a side file, so the GUI can
save polar assignments: table `t` is named by the caller's `names[t]` (the
caller writes the tables, with `write_polar_csv`), one line per section
with a polar, none for the others. Reading it back gives the polars again
bit for bit; `SideFileWriteError` refuses what could not read back (a
file name with `,` or `;`, two tables under one name, a surface whose name
an earlier surface also has).
`save_case_polars` saves a case's polars in one call: the side file
beside the `.avl` file (replacing any) and each table as a CSV under its
name in that folder. `SaveCasePolarsError` refuses, before writing
anything, a table name with a folder part or one that would replace the
case's own `.avl`, mass, run or side file.
`polar_summary` lists, per surface and section, the table a section uses
and that table's Reynolds, Mach and cl ranges (`SectionPolarSummary`), for
`volar check` and the GUI's tree; `polar_summary_text` prints it, one line
per section, `none` for a section without a polar.

A line `flap CONTROL, 0 = up.csv; 10 = ten.csv; 20 = twenty.csv` gives a
control one polar per deflection (degrees, increasing), each with the same
rows of alpha, for the stall model (T1594, [decambering.md](decambering.md)).
`volar_aero::side_flaps::read_side_file_with_flaps` reads them with the other
lines, as a `FlapTable` per control, and `write_flap_line` writes one
(`side_flaps.rs`).
`volar stall`, `volar solve --decamber` and Python's `Prepared.stall` give
the strips the control moves the polar of their deflection, between the
table's by straight lines (T2727); a deflection outside the table stops with
the strip's name. `volar check` lists the tables, one line each. Every other
command refuses the lines, as `read_side_file` does, since its lookups have
no use for them, and so does a side file with the `swept` line below.

A side file whose first line is `swept` switches on simple sweep theory
(`side_file_swept`), and `volar check --polars` says so after its count
line (T1438). Every command honours it (Kaishi's choice, 2026-12-20,
T1456): `volar polars` for NAME.polars or `--polars FILE` (T1457), and
every other `--polars FILE` read (solve, trim, run, derivs, hinge, shear,
loads, grid, modes, response, locus) puts the polars on the mesh swept (`SpanPolars::swept`), so
`volar solve b737.avl --polars swept.polars` trims as
`trim_case_with_polars` with that file as b737.polars
(volar-cli test polars_swept_cli.rs), and `volar check --polars FILE --solve`
names it in its summary line (`NAME.avl: solved 1 run case, with simple
sweep theory, 0 failed, 0 warnings`, T1458). A text listing solved with
it (solve, trim, run, derivs, hinge, shear) opens with the line `Section
polars: swept.polars (simple sweep theory)`; with plain polars the
listings stay AVL's (T1461). `volar modes --table` prints the same line first, and
`volar locus` as a `#` comment before its table; the eigenvalue text of
`volar modes` and its `--eig` file hold it in their second line, which AVL
leaves blank, so AVL's MODE menu still reads them (T1483, T2631);
`volar response` and `volar bode` stay a bare CSV (T1481, T3054). On b737 with one table on every section
(cd 0.0062 at cl 0.25 for Re 1e6, 0.004 for Re 1e8; the volar-cli test
polars_swept_cli.rs writes it), `volar solve b737.avl --polars swept.polars`
trims run case 1 to CDvis 0.01523, against 0.02144 with the same file
without the line: the swept wing's strips read their polar at a larger
cl over a smaller dynamic pressure (T1463). For `test.avl` with `test.polars` behind
that line, the side file's part of `volar check test.avl --polars
test-swept.polars` is:

```text
test-swept.polars: 4 of 6 sections have a polar (2 polar tables)
test-swept.polars: simple sweep theory on (swept)
Wing    section 1: table 1, Re 5.000e5 to 2.000e6, Mach 0.00 to 0.00, cl -0.300 to 0.900
Wing    section 2: table 2, Re 5.000e5 to 2.000e6, Mach 0.00 to 0.00, cl -0.280 to 0.850
H-stab  section 1: table 1, Re 5.000e5 to 2.000e6, Mach 0.00 to 0.00, cl -0.300 to 0.900
H-stab  section 2: table 1, Re 5.000e5 to 2.000e6, Mach 0.00 to 0.00, cl -0.300 to 0.900
V-stab  section 1: none
V-stab  section 2: none
test-swept.polars: note: no section polar covers strips 37-41 (profile drag: 36 strips from section polars, 0 from CDCL lines, 5 without)
```

## How a strip's cd and cm are found (`volar_aero::polar`)

- `lookup` gives a `SectionPolar` (cd, cm and their slopes `dcd/dcl` and
  `dcm/dcl`) at the strip's section lift coefficient cl: linear in cl
  within a set (`set_at_cl`), then linear in log(Re) between the two
  nearest Reynolds numbers, then linear in Mach between the two nearest
  Mach numbers. Past an edge each step clamps and says so in `Clamped`
  (`Clamped::any` tells whether any step did). At a table point the row is
  returned exactly.
- A strip between two sections blends its two sections' lookups with
  AVL's own `CDCL` weights: `strip_weights` gives each strip's
  `StripWeight` (its surface, left section and fraction), and
  `strip_lookup` blends. A section without a polar counts as zero, as a
  section without `CDCL` does in AVL. A strip with a polar at neither
  section keeps the `.avl` file's own `CDCL` drag
  (`StripWeight::cdcl_drag`, T2657), or none without one; a `CDCL` whose
  CL values can't be ordered adds none there, as AVL's CDCL returns zeros.
  `StripWeight::drag_source` names which of the three a strip takes
  (`DragSource`, T2669), and `volar check` counts them when some strip has
  no section polar.
- Each strip's Reynolds number is `V c / nu`: `strip_reynolds` takes the
  speed, the length unit and an `Atmosphere` from the ISA (`isa`, with
  its constants `ISA_T0`, `ISA_P0`, `ISA_LAPSE`, `ISA_R`, `ISA_G0`, and
  Sutherland's law with `SUTHERLAND_C1`, `SUTHERLAND_S`;
  `Atmosphere::kinematic_viscosity` gives `nu`). For a run case,
  `strip_reynolds_for_case` takes the run case's velocity and finds the
  ISA altitude of its density (`isa_altitude`); a density outside -2 to
  20 km gives `DensityOutsideIsa`. `strip_conditions_for_case` gives
  both inputs of the lookup per strip as `StripConditions` (Reynolds and
  Mach numbers; every strip at the run case's Mach, as AVL leaves it),
  or `strip_conditions_swept` with simple sweep theory (each strip at
  the run case's Mach times `quarter_chord_sweep_cos`, an option), which
  serializes with the default `serde` feature. As in AVL, a run case's
  velocity and density are in the mass file's named units (`Lunit =
  0.3048 m` makes them m/s and kg/m^3, the units its `.run` file prints),
  while the geometry is in `Lunit` (0.3048 m): `unit_scales` reads both
  from the mass file (`UnitScales`: metres per `Lunit`, and the SI size
  of the velocity and density units, from the names m, cm, mm, km, ft,
  in, kg, g, slug, lbm, s, ms, min; `UnknownUnit` otherwise; SI without a
  mass file) and `strip_conditions_in_units` turns the run case into SI
  first, which every case-level call does; `solve_with_conditions`
  solves with each strip at its own Reynolds and Mach number, and
  `trim_with_conditions` and `solve_batch_with_conditions` do the same
  for trims and sweeps.
- `PolarSession` keeps all of it for one case and run case
  (`PolarSession::for_case` builds it from files, `PolarSession::new` from
  polars and conditions in memory; `PolarSession::setup`,
  `PolarSession::solve`, `PolarSession::trim` and `PolarSession::sweep`
  use it), so a front end holds one object.

## Solving and trimming with polars

- `polar_drag` and `polar_moment` build the per-strip functions that
  `Prepared::solve_with_polars` and `Prepared::solve_with_polar_moments`
  take. The drag replaces `CDCL`'s on the strips the polars cover; the
  section moment adds `cm` times the strip's chord, its area and its local
  dynamic pressure to the strip's moment about its spanwise axis. Their
  slopes enter the derivatives, so the stability derivatives and the trim
  Jacobian include them.
- The polar's `cm` counts once (T3171, Kaishi's choice of 2026-12-26). The
  lattice gives a cambered airfoil's strip the moment of its camber line
  already, and a polar measured or computed on that airfoil holds it too, so
  `section_moment` takes the camber line's part out where a polar covers the
  strip: `camber_moment`, the strip's own vortices and camber slopes in plane
  flow, with the strip's sweep and Mach number (on a wing 1000 chords wide it
  is the lattice's own to 5e-6, `camber_moment.rs`). What the lattice gives a
  flat section stays: the planform's chordwise loading, a deflected flap's
  moment and the pitch rate's, which a polar of the undeflected section does
  not know. So a polar table whose `cm` is 0 says that the section has no
  moment; before this change such a table left the camber's in. `volar
  stall`'s `Cm` counts the same way (T3184): the polar's `cm`, and a
  deflected control's `control_moment`.
- `solve_with_span_polars` does both in one call at given Reynolds
  numbers (`PolarSolveError` when the count is wrong);
  `solve_case_with_polars` solves a run case whose variables are set
  directly, with the case's side file and the run case's Reynolds numbers;
  `trim_case_with_polars` trims a run case with them (through
  `exec::exec_with_polars`). Their errors are `CasePolarSolveError`.
- `solve_with_span_polars_clamps` solves as `solve_with_span_polars` and
  also lists the strips whose lookups clamped (`StripClamps`: each strip
  with its `Clamped`), so a caller can warn about polars used past their
  edges; `trim_case_with_polars_clamps` does the same for a trim, at the
  trimmed state.
- `solve_batch_with_polars` solves many states (a sweep) in parallel,
  each exactly as `solve_with_span_polars` solves it alone;
  `solve_batch_with_polars_clamps` adds each state's clamped strips.
- Sweep tables: `polar_row` turns a state into a sweep row and its clamp
  count, `polar_table_csv` writes the sweep table of `volar_aero::sweep`
  with a `CLAMPED_COLUMN` (`clamped`, the number of clamped strips) before
  `error`, and `read_polar_table_csv` reads it back exactly.
- Section polars from a sweep: `strip_polars` turns an alpha sweep's
  solutions into one `PolarSet` per strip (alpha in degrees, the strip's
  cl, cd and c/4 moment as AVL's FS listing prints them) at given strip
  Reynolds numbers, for the GUI to plot; write each with
  `write_polar_csv`, one strip per file. `StripPolarsError` refuses
  mismatched counts, no states, alphas that do not increase and mixed
  Mach numbers.
  `PolarSession::strip_polars` does the same for a sweep solved through a
  session, each strip's set at the session's Reynolds and Mach number for
  that strip; `PolarSession::strip_polar_with_table` pairs such a set
  with the strip's section lookups at the same cl (cd and cm per row), so
  the GUI can draw the sweep's strip polar and its section polar together.
  `strip_polars_csv` writes both in one CSV (`STRIP_POLARS_HEADER`:
  strip, Reynolds and Mach number, alpha, cl, cd, cm, and the table's cd
  and cm, empty for a strip without a polar) and `read_strip_polars_csv`
  reads it back exactly (a `StripPolarsTable`); `StripPolarsCsvError`
  names the line that does not read.
  `PolarSession::strip_polars_csv_for` does the whole chain from a list
  of states (solve, strip polars, table lookups, CSV), with no design
  changes; `PolarSession::strip_polars_csv_for_with` takes the design
  variables' changes too; `StripPolarsForError` names a state that did not solve.
- Loads: `PolarSession::loads` gives a state's element loads with each
  strip's profile drag from the session's polars
  (`Prepared::loads_with_polars`, see docs/loads.md); the loads add to
  the polar solve's total force. The section pitching moments are
  couples, not forces: `PolarSession::section_couples` gives each strip's
  (per unit dynamic pressure, geometry axes), and the loads' moment plus
  the couples is the solve's. `PolarSession::loads_with_couples` returns
  both in one list (the couples as `couple` loads at each strip's quarter
  chord), so one loads CSV holds everything that adds to CFTOT and CMTOT,
  and `PolarSession::loads_with_couples_batch` does it for many states in
  parallel.
- Sweep theory saved with a case: a side-file line holding only
  `SWEPT_KEYWORD` (`swept`) switches it on for the case.
  `side_file_swept` finds the line, `case_polars_swept` reads it from a
  case's side file, `write_side_file_with_sweep` and
  `save_case_polars_with_sweep` write it first, and
  `PolarSession::for_case`, `solve_case_with_polars` and
  `trim_case_with_polars` then use the swept session.
- Simple sweep theory (VOLAR's option, off by default):
  `PolarSetup::swept` sets the setup's `sweep_cos` to each strip's
  `quarter_chord_sweep_cos`; every lookup through the setup then asks the
  polar at `cl / cos^2` and scales the cd and cm it gives by `cos^2`, back
  to the strip's free-stream dynamic pressure (the slopes are unchanged).
  An unswept wing solves bit for bit as without it.
  `PolarSession::swept` switches it on for a session: the setup's lookups
  and the strips' Mach numbers (times their cosines, as
  `strip_conditions_swept` gives them) together.
  `SpanPolars::swept` carries the same sweep with the polars themselves
  (`SpanPolars::sweep_cos`): `polar_drag`, `polar_moment` and every solve
  and trim through the polars then ask strip j's polar at `cl / cos^2` and
  its Mach number times its cosine, and add the wave drag at that Mach
  number, so a solve, trim or wave drag share equals the swept session's
  bit for bit on b737 (`polar_span_swept.rs`). Sweeping both the polars
  and their setup panics; `PolarSession::new` takes swept polars' sweep
  over, so such a session is the plain polars' swept one (T1464); a sweep
  built on a mesh of another strip count is refused
  (`PolarSolveError::SweepCount`, T1465).

## Modes

A state trimmed with polars carries the polars' slopes in its solution's
derivatives, so `sys_inputs` of that solution builds MODE's system with
them: on plane, a section cm of -0.03 - 0.05 cl raises the short period
from 6.74 to 7.05 rad/s (`polar_modes.rs`). Sections without a polar give
SYSMAT's system bit for bit.

## Command line

Every `volar` command that solves takes the side file with `--polars FILE`
(see [docs/cli.md](cli.md)), and `volar check`, `volar polars` and
`volar stall` read NAME.polars beside the .avl file unless `--polars` names another:

- `volar solve`, `volar trim`, `volar run`: the totals, strips and trim with
  the polars' drag and moments; a case that needs trim is trimmed with
  them.
- `volar derivs`, `volar hinge`, `volar shear`: AVL's listings at the state
  solved (and trimmed) with the polars.
- `volar loads`: the viscous loads hold each strip's polar drag; with
  `--couples` a `couple` line per strip holds its section moment (T1118).
- `volar modes`: each case trimmed with the polars from a fresh session
  (as `volar trim --polars`), then its eigenvalues. Without `--polars` it
  follows AVL's session, whose bodies keep the reference point of the
  session's first case in their rate derivatives. So the two differ, even
  with polars that add no drag, for the later cases of a model with bodies
  whose cases move the CG: on bd2.avl with flat sections (CG 3.5 in case 1
  to 6.5 in case 7) by 0 in case 1 and up to 0.16 % of an eigenvalue in case
  7. Polars also replace the moment of an airfoil's camber, which the flat
  sections leave out here. Alone in its
  run file, or with `--fresh` (T3099), case 7 gives the same eigenvalues
  with and without them.
- `volar response`, `volar bode`, `volar locus`: the system of `volar modes
  --polars` (the case trimmed with the polars, then SYSMAT), its time
  response to a control step or gust, its gains and phases to a sine of
  either, and its root locus over speed or mass. The locus keeps the state
  trimmed at the run case's own speed; `volar locus --trim-each` (T1297)
  trims every speed again, since the strips' Reynolds numbers change with it
  (with `--level` also with the density): each row is then what `volar modes
  --polars` gives for a run file with that speed and density.
- `volar grid`: each state of the sweep with the polars, one setup per
  Mach number and reference point.
- `volar polars`: every strip's polar over an alpha sweep about a run
  case's state (its Reynolds and Mach number, cl, cd and cm, and its
  table's cd and cm at that cl; a case that needs trim is trimmed with the
  file's own drag, or with the polars, as `volar trim --polars` does it,
  with `--trim-with-polars`), as CSV or JSON, and with `--parquet FILE`
  as a Parquet file too (`strip` an integer, the rest doubles, null where
  the CSV's cell is empty).
- `volar stall`: the lift curve past stall, every strip decambered onto its
  polar (see [decambering.md](decambering.md)); it needs polars with rows
  past their largest lift, such as `stall.polars` below.
- `volar check`: the side file's sections and tables, the strips no section
  covers, and every line it refuses with its reason (T3068). The commands
  that solve stop at the first.

A strip whose lookup reads past a table's edge (cl, Reynolds or Mach
number) is named on stderr, and with `--json` in a `clamped` list per case
or per grid state (see [docs/cli-json.md](cli-json.md)). On test.avl with
its run file and side file beside it:

```console
$ volar check test.avl
$ volar solve test.avl --polars test.polars
$ volar trim test.avl --polars test.polars --json
$ volar derivs test.avl --polars test.polars
$ volar hinge test.avl --polars test.polars
$ volar shear test.avl --polars test.polars
$ volar loads test.avl --polars test.polars -o test-loads.csv
$ volar run test.run --polars test.polars
$ volar modes test.avl --polars test.polars
$ volar response test.avl --polars test.polars --control elevator --step 1 --time 2
$ volar bode test.avl --polars test.polars --control elevator --frequency 0.1:100:7
$ volar locus test.avl --polars test.polars --speed 20:40:3
$ volar locus test.avl --polars test.polars --speed 20:40:3 --trim-each
$ volar grid test.avl --polars test.polars --vary alpha=0:8:3
$ volar polars test.avl --alpha 0,4,8 --json
$ volar stall test.avl --polars stall.polars --alpha 0:16:5
```

### When a case cannot be trimmed

A run case no trim reaches stops with AVL's own message, after the
command's name and the run case's, on stderr, with exit code 1. Every
command above that trims shares it. For a copy of test.avl's files named
`untrim` whose run case asks for a CL of 50 (`alpha -> CL = 50.0000`), with
`--polars untrim.polars` and the options of the examples above:

```text
volar solve: run case 1 of untrim.run: Cannot trim.  Alpha too large.  a =   519.72433381069982
volar trim: run case 1 of untrim.run: Cannot trim.  Alpha too large.  a =   519.72433381069982
volar run: skipped run case 1 of untrim.run: Cannot trim.  Alpha too large.  a =   519.72433381069982
volar run: 1 of 1 run case failed to trim and was skipped
volar derivs: run case 1 of untrim.run: Cannot trim.  Alpha too large.  a =   519.72433381069982
volar hinge: run case 1 of untrim.run: Cannot trim.  Alpha too large.  a =   519.72433381069982
volar shear: run case 1 of untrim.run: Cannot trim.  Alpha too large.  a =   519.72433381069982
volar loads: run case 1 of untrim.run: Cannot trim.  Alpha too large.  a =   519.72433381069982
volar modes: run case 1 of untrim.run: Cannot trim.  Alpha too large.  a =   519.72433381069982
volar response: run case 1 of untrim.run: Cannot trim.  Alpha too large.  a =   519.72433381069982
volar bode: run case 1 of untrim.run: Cannot trim.  Alpha too large.  a =   519.72433381069982
volar locus: run case 1 of untrim.run: Cannot trim.  Alpha too large.  a =   519.72433381069982
volar grid: run case 1 of untrim.run: Cannot trim.  Alpha too large.  a =   519.72433381069982
volar polars: run case 1 of untrim.run: Cannot trim.  Alpha too large.  a =   519.15604223096796
volar stall: run case 1 of untrim.run: Cannot trim.  Alpha too large.  a =   519.15604223096796
```

`volar run` goes on with the file's other cases, so it also counts the
skipped ones. `volar polars` and `volar stall` trim without the polars (they
look their strips up at the trimmed state), so their last angle differs;
`--trim-with-polars` makes either trim with them. With `--json`,
the commands with a `cases` list (`volar solve`, `trim`, `run`, `derivs`,
`hinge`, `shear` and `modes`) put the message in the `skipped` list instead
(see [docs/cli-json.md](cli-json.md#when-a-run-case-cant-be-trimmed)). A trim that runs out
of steps says `Trim convergence failed` in the same place.

## From XFOIL to a side file

`tools/polars/xfoil_to_csv.py` joins XFOIL polar files into one polar CSV
(see `tools/polars/README.md`). With the two sample files of
`tests/data/polars-xfoil/` copied beside test.avl:

```console
$ python3 tools/polars/xfoil_to_csv.py naca2412_re5e5.pol naca2412_re1e6.pol > naca2412.csv
```

a side file `xfoil.polars` names the CSV for the wing and stabilizer
sections:

```text
# test.avl: polars for the wing and the stabilizer
Wing, 1, naca2412.csv
Wing, 2, naca2412.csv
H-stab, 1, naca2412.csv
H-stab, 2, naca2412.csv
```

and `volar check` shows what each section gets:

```console
$ volar check test.avl --polars xfoil.polars
 Mach =    0.0000

    0 Bodies
    5 Solid surfaces
   41 Strips
  294 Vortices

    4 Control variables
    0 Design parameters
test.avl: loaded, 5 surfaces and 0 bodies (images included), 0 warnings
test.avl: note: the wake of Wing passes 0.0908 from H-stab, inside its vortex cores (radius up to 1.06), so the downwash there depends on the mesh; strips of Wing no wider than 0.045 or `CORE` 0 0.22 1 keep them apart
xfoil.polars: 4 of 6 sections have a polar (1 polar table)
Wing    section 1: table 1, Re 5.000e5 to 1.000e6, Mach 0.00 to 0.00, cl -0.212 to 1.130
Wing    section 2: table 1, Re 5.000e5 to 1.000e6, Mach 0.00 to 0.00, cl -0.212 to 1.130
H-stab  section 1: table 1, Re 5.000e5 to 1.000e6, Mach 0.00 to 0.00, cl -0.212 to 1.130
H-stab  section 2: table 1, Re 5.000e5 to 1.000e6, Mach 0.00 to 0.00, cl -0.212 to 1.130
V-stab  section 1: none
V-stab  section 2: none
xfoil.polars: note: no section polar covers strips 37-41 (profile drag: 36 strips from section polars, 0 from CDCL lines, 5 without)
```

Every command of the section before then takes `--polars xfoil.polars`;
with test.run beside it, for example:

```console
$ volar polars test.avl --polars xfoil.polars --alpha 0,4 --json
```

At alpha 4, H-stab strip 29 sits at Re 946805 and cl 0.4356, inside the
table, so its `table_cd` of 0.007087 is `volar_aero::polar::lookup` of
naca2412.csv there (between the Re 500000 and Re 1000000 sets). Most wing
strips run at Re 2050000, past the table's largest Reynolds number, and
`volar polars` names them on stderr.

## Choosing the Reynolds numbers to run

A table that does not reach a strip's Reynolds number clamps its lookup
there, so run XFOIL (or another source) over the strips' range
(`tools/polars/README.md`, "Which Reynolds numbers to run"). VOLAR gives
that range, over the strips that have a section polar, in four places
(T1453, T1454, T1480, T1484-T1487):

- `re_range` (`[lo, hi]`, null when no strip has a polar) in every
  `--polars --json` output: `volar polars`, each case of `volar solve`,
  `derivs`, `hinge`, `shear`, `trim` and `run`, `volar modes` per case,
  `volar response`, `volar bode` and `volar locus`, and once in `volar grid` (no `--vary`
  quantity moves it); `volar polars --json` also names the strip, surface
  and sections at each end (`re_range_at`, T1574), so you know which
  section's table to extend;
- a note on stderr after a Reynolds number clamp warning, in the text
  output of those commands (`volar polars` CSV included), which names the
  strip, surface and sections at each end (T2658);
- a note line per such run case in `volar check --polars FILE --solve`,
  which names the strip, surface and sections at each end too (T2656).

For test.avl with test.run and test.polars the strips with a polar run
from Re 872386.4824748174 to Re 2050269.5977858643; the tables' 500000
to 2000000 leave the top of that range (wing root strips) clamped.
For b737 (run case 1, with b737.mass's units) with one table on every
section of every surface (the swept side file of
crates/volar-cli/tests/polars_swept_cli.rs) the strips run from Re
7113613.576856506 to Re 249925948.07127154; that test's table, at
1000000 and 100000000, leaves the top of the range clamped (T1493).

## Cost

Polars add a table lookup per strip and state on top of the exact solve.
The cost budget (`cargo run --release -p volar-aero --example budget`,
limits in `tools/bench/budget.txt`) times a 25-alpha sweep with one table
on every section against the same sweep without polars. Measured on
2026-12-11 (4 cores): b737 388 ms with polars, 397 ms without (0.98x,
within the noise; 1.37x before the strips' weights were built once per
sweep); plane 1.7 ms and 1.5 ms (1.14x). The budget allows 3x.

For many states of one configuration, build a `PolarSetup` once
(`PolarSetup::new`: the polars and every strip's weights) and solve each
state with `solve_with_polar_setup`; `solve_batch_with_polars` does this
for you. Each strip's lookup is shared by its drag and its moment.
`trim_with_polar_setup` trims through a setup the same way (and returns
the trimmed state's clamped strips).

## Example

```rust
use volar_aero::exec::{OperatingPoint, Prepared};
use volar_aero::polar::{SpanPolars, isa, solve_with_span_polars, strip_reynolds};
use volar_geom::{Vec3, mesh::Mesh};
use volar_io::{avl::parse_avl, polar::read_polar_csv};

let avl = parse_avl(
    "Wing\n0.0\n0 0 0.0\n8.0 1.0 8.0\n0.25 0.0 0.0\n0.0\n\
     SURFACE\nWing\n6 1.0 12 1.0\nYDUPLICATE\n0.0\n\
     SECTION\n0 0 0 1 0\nSECTION\n0 4 0 1 0\n",
)
.unwrap();
let mesh = Mesh::from_avl(&avl, std::path::Path::new("."), false).unwrap();
let table = read_polar_csv(
    "re,mach,alpha,cl,cd,cm\n\
     5e5,0,-4,-0.30,0.011,-0.020\n5e5,0,8,0.90,0.016,-0.050\n\
     2e6,0,-4,-0.32,0.008,-0.025\n2e6,0,8,0.95,0.012,-0.055\n",
)
.unwrap();
// Both sections of the one surface use the table.
let polars = SpanPolars { tables: vec![table], sections: vec![vec![Some(0), Some(0)]], karman_tsien: false, wave_drag: None, sweep_cos: None };
// 30 m/s at 1000 m, the geometry in metres.
let re = strip_reynolds(&mesh, 30.0, 1.0, &isa(1000.0).unwrap());
let xref = [0.25, 0.0, 0.0];
let prepared = Prepared::new(&avl, &mesh, 0.0, xref, xref).unwrap();
let point = OperatingPoint {
    alpha: 4f64.to_radians(),
    beta: 0.0,
    wrot: Vec3::ZERO,
    delcon: Vec::new(),
    mach: 0.0,
    xyz_ref: xref,
    cdref: 0.0,
};
let with = solve_with_span_polars(&prepared, &avl, &mesh, &point, &[], Some(&polars), &re).unwrap();
let without = solve_with_span_polars(&prepared, &avl, &mesh, &point, &[], None, &re).unwrap();
// The polars add profile drag and a nose-down section moment.
assert!(with.totals.cdv > 0.008 && without.totals.cdv == 0.0);
assert!(with.totals.loads.cm.y < without.totals.loads.cm.y);
```

## Worked example: b737 with section polars

b737's run case 1 trims CL 0.544 with alpha and Cm 0 with the elevator at
Mach 0.7, 250 m/s and 0.38 kg/m^3 (an ISA altitude near 10.7 km). AVL
trims it with no profile drag (the file has no `CDCL` lines). With one
NACA-like section polar on the wing, stab, horizontal fuselage and
nacelles (Reynolds numbers 1e6, 1e7 and 1e8 at Mach 0 and 0.8, cd 0.006
to 0.017, cm about -0.05) and a symmetric one (cm 0, cd even in cl) on
the fin and the vertical fuselage surfaces, at the strips' own Reynolds
numbers (7.1e6 to 2.5e8; 31 strips run past the tables' largest Reynolds
number and are clamped there), the trim and MODE's longitudinal
eigenvalues change as below. The section cm needs 5.0 degrees more
nose-down elevator, alpha rises 0.6 degrees to hold CL, the profile drag
triples CD, and the phugoid's damping, which grows with CD/CL, nearly
triples too. The trim stays symmetric (Cl and Cn below 1e-12) and
`mode_infos` names every mode. With flat sections instead of its airfoils,
b737 trims with zero-cd, zero-cm polars as without polars, bit for bit.
`polar_b737_example.rs` computes these numbers and fails if they drift from
the table by more than 1e-6.

A cambered polar on the fin and the vertical fuselage surfaces would act
about axes in the plane of symmetry: those section moments roll and yaw
the airplane (Cl -0.023, Cn -0.039 at the trim, which holds only CL and
Cm) and the phugoid picks up bank angle and side drift
(`b737_polar_coupling_source`); `symmetry_plane_warnings` names such
surfaces (`SymmetryPlaneWarning`), and `volar check --polars` prints each
as a `FILE: warning: ...` line after the side file's report (T1181; in
the JSON, `symmetry_plane_warnings`); the commands that solve with
`--polars` (`volar solve`, `trim`, `derivs`, `hinge`, `shear`, `loads`,
`run`, `grid`, `modes`, `response`, `locus`) prints them once per run on
stderr, unless `-q` (T1509-T1512). At an inner table point, and within
`ROW_SLOPE_BAND` (round-off) of one, `set_at_cl` gives the mean of the two
segments' slopes, so a symmetric section at zero lift has no one-sided
drag slope.

| Value | AVL (no polars) | with polars | change |
| --- | --- | --- | --- |
| alpha (deg) | 1.918400 | 2.508724 | 0.590324 |
| elevator (deg) | 0.896804 | -4.117847 | -5.014652 |
| CL | 0.544438 | 0.544438 | 0.000000 |
| CD | 0.010529 | 0.030629 | 0.020100 |
| Cm | 0.000000 | 0.000000 | 0.000000 |
| short period, real (1/s) | -0.690101 | -0.695558 | -0.005457 |
| short period, imaginary (rad/s) | 1.658740 | 1.693022 | 0.034282 |
| phugoid, real (1/s) | -0.000989 | -0.002725 | -0.001736 |
| phugoid, imaginary (rad/s) | 0.051791 | 0.051038 | -0.000753 |

With simple sweep theory on (`PolarSession::swept`) the same polars,
solved at AVL's trimmed state of run case 1 (alpha 1.918 degrees,
elevator 0.897 degrees), give each strip's section values at its
quarter-chord sweep: the profile drag and the section moments shrink by
cos^2 of the sweep, and the strips' Mach numbers by cos. Each wing strip's
cosine equals the one computed from its section interval in `b737.avl`
(with the surface's SCALE) to 1e-12. The same test checks this table.

| Value | polars | polars, swept | change |
| --- | --- | --- | --- |
| profile CD | 0.019008 | 0.013336 | -0.005673 |
| total CD | 0.029537 | 0.023865 | -0.005673 |
| total CL | 0.544438 | 0.544438 | 0.000000 |
| total Cm | -0.338862 | -0.219320 | 0.119542 |

Trimmed with simple sweep theory (run case 1 through
`PolarSession::swept`, then `PolarSession::trim`), the smaller section
moments need 1.8 degrees less nose-down elevator and the smaller profile
drag lowers CD by a fifth; the short period, the phugoid, the Dutch roll
and the roll mode move little (the Dutch roll is the oscillation with the
largest sideslip in its eigenvector, the roll mode the most negative real
eigenvalue of a mostly lateral vector).
The swept trim meets CL and Cm to 1e-10. The table compares the swept trim
with the unswept one of the first table; `b737_swept_trim` checks it.

| Value | with polars | with polars, swept | change |
| --- | --- | --- | --- |
| swept alpha (deg) | 2.508724 | 2.300544 | -0.208180 |
| swept elevator (deg) | -4.117847 | -2.347512 | 1.770335 |
| swept CL | 0.544438 | 0.544438 | 0.000000 |
| swept CD | 0.030629 | 0.024451 | -0.006177 |
| swept Cm | 0.000000 | 0.000000 | 0.000000 |
| swept short period, real (1/s) | -0.695558 | -0.693880 | 0.001678 |
| swept short period, imaginary (rad/s) | 1.693022 | 1.689676 | -0.003346 |
| swept phugoid, real (1/s) | -0.002725 | -0.002241 | 0.000484 |
| swept phugoid, imaginary (rad/s) | 0.051038 | 0.051070 | 0.000032 |
| swept Dutch roll, real (1/s) | -0.307420 | -0.303364 | 0.004056 |
| swept Dutch roll, imaginary (rad/s) | 1.866466 | 1.867890 | 0.001424 |
| swept roll mode (1/s) | -2.534127 | -2.545373 | -0.011246 |

## Critical Mach number per strip (`volar_aero::compress`)

`volar_aero::compress::critical_mach` gives a section's critical Mach number from Korn's equation with simple sweep theory, as W. H. Mason gives it (AIAA 90-3262): `M_dd = kappa / cos L - (t/c) / cos^2 L - cl / (10 cos^3 L)` and `M_cr = M_dd - (0.1/80)^(1/3)`, the offset from Lock's drag rise `cd = 20 (M - M_cr)^4`. `kappa` is the section's technology factor (`KAPPA_CONVENTIONAL` 0.87, `KAPPA_SUPERCRITICAL` 0.95) and `L` the quarter-chord sweep, which `quarter_chord_sweep` takes from a strip's two edges. `strip_critical_machs` does every strip at its own cl and t/c. `strip_thickness_ratios` gives each strip's t/c: the largest full thickness of each section's shape (`section_thickness_ratio`, 0 for a flat section) blended across the strip with the `CDCL` weights (`strip_thickness.rs`). With t/c 0.12, cl 0.5 and kappa 0.95, M_dd is 0.7800 and M_cr 0.6723 unswept, and M_dd is 0.8600 at 30 degrees (`korn_critical_mach.rs`). It is an estimate for flagging strips near drag rise. The solve does not use it. `lock_wave_drag` gives Lock's wave drag `20 (M - M_cr)^4` above the critical Mach number (exactly 0 at and below it; 1.25e-4 at `M_cr + 0.05`; slope 0.1 at Korn's drag divergence), and `strip_wave_drags` every strip's (`lock_wave_drag.rs`). `SpanPolars::wave_drag` (a `WaveDrag` from `WaveDrag::new`: kappa, every strip's thickness ratio and sweep) adds it to each strip's profile drag in polar solves and trims (`WaveDrag::add`), with its slope in cl (`WaveDrag::at`: `8 (M - M_cr)^3 / cos^3 L`), and `volar solve` and `volar trim --polars FILE --wave-drag KAPPA` turn it on (`polar_wave_drag.rs`). The rise is looked up at each strip's solved cl in the swept setup too (`PolarSetup::swept`), so a 30 degree swept wing gains exactly `WaveDrag::at` on every strip (`polar_wave_swept.rs`). `volar polars --critical-mach --wave-drag KAPPA` gives each row's wave drag in a column `cdw` after `mcr`, and its `mcr` then uses the given kappa, so each cdw is `lock_wave_drag` of the row's own mcr (without `--wave-drag`, mcr is the conventional 0.87's, or `--kappa KAPPA`'s). In JSON, every output made with `--wave-drag` holds the top-level `wave_drag`, the kappa (T1355); `volar grid --json --polars` rows (T1371) and the cases of `volar solve`, `trim` and `run --json` (T1412) and of `volar derivs`, `hinge` and `shear --json` (T1415) hold `cdw` (`volar loads --json` at its top, T1417; `volar modes --json` cases at their trimmed state, T1418, and `volar response` and `locus --json` at their top, T1419), the wave drag's share of CD: each strip's wave drag taken through the solve's own lookups and projection (`wave_drag_share`; `wave_drag_share_with_conditions` and `PolarSession::wave_drag_share` for a session's own strip conditions and swept setup, T1427), so it equals the rise of CD and CDvis over the same solve without `--wave-drag` to rounding, and `volar polars --json` rows hold each strip's own `cdw` (T1360) and each alpha its share through the sweep's own session, swept side files too (T1428).

`volar solve --critical-mach` lists every strip's critical Mach number after the other listings, with or without section polars: its cl, thickness ratio and quarter-chord sweep, `Mcr`, and how far the case's Mach number is above it; `volar trim --critical-mach` lists it at the trimmed state. A strip past its critical Mach number is marked `past`, one within 0.05 below it `near`. The technology factor is `--kappa`'s, `--wave-drag`'s, or 0.87. On b737 at Mach 0.78, 75 of the 137 strips are past it: 50 of the wing's 52 (9.6 % thick) and the rest on flat plates without sweep (the nacelles and one fuselage strip), where Korn's equation says little. With `--json` each strip gains `t_c`, `sweep` and `mcr`, and Python's `volar.solve(path, critical_mach=True, kappa=...)` returns the same (crates/volar-cli/tests/solve_critical_mach.rs; the rows come from `volar_aero::compress::strip_critical_rows`, a `StripCritical` each).

`volar grid --critical-mach` counts them at every state of a sweep in the column `past_mcr`, so a Mach sweep shows where drag rise starts: b737 at its case's angle of attack and controls has none past it at Mach 0.6, then 4, 44, 60 and 79 of its 137 strips at 0.65, 0.7, 0.75 and 0.8. With `--json` each row names them (crates/volar-cli/tests/grid_past_mcr.rs).

## Karman-Tsien correction (`volar_aero::compress`, an option)

Section polars measured at Mach 0 can be used at higher Mach numbers through the Karman-Tsien rule, `c = c0 / (beta + M^2 / (1 + beta) * c0 / 2)` with `beta = sqrt(1 - M^2)` (`karman_tsien`, `karman_tsien_inverse`, `karman_tsien_slope`). `lookup_karman_tsien` takes the solve's cl back to the table's Mach-0 lift, looks cd and cm up there at Mach 0, gives cd as it is and cm through the rule, and carries the slopes by the chain rule. At Mach 0 it is `lookup` bit for bit (`karman_tsien.rs`). `SpanPolars::karman_tsien` makes every strip lookup of a polar solve or trim use it (`polar_karman_tsien.rs`), and `volar solve --polars FILE --karman-tsien` and `volar trim --polars FILE --karman-tsien` turn it on. With the rule on, a solve or trim (and `volar derivs`, `hinge`, `shear`, `run` and `loads`, T1381, and `modes`, `response` and `locus` at each trimmed case, T1384) names on stderr the strips whose Korn critical Mach number (conventional kappa, `--kappa KAPPA`'s, or the kappa of `--wave-drag` when it is given, so the strips named are the ones the rule adds drag to; the strip's cl and `strip_thickness_ratios`) its Mach number passes, where the rule no longer holds. `volar grid` names them once for all its states, each at its own Mach number. It also names, in a second line, the strips within 0.05 below their critical Mach number at any of its states. A second line names the strips whose critical Mach number is less than 0.05 above the Mach number (`mcr - 0.05 < M <= mcr`, plan C3): drag rise is near there.

### Karman-Tsien against Prandtl-Glauert (T1286)

AVL scales the whole lattice by Prandtl-Glauert; the Karman-Tsien option changes only the section polars' lookups. With no polar tables, a polar solve with the rule on or off gives the plain solve bit for bit, and the plain solve gives AVL's totals on T363's dumps of vanilla at Mach 0.3, 0.6 and 0.8 to 1e-12 of the row's peak (crates/volar-aero/tests/kt_vs_pg.rs). For scale, the rule's own lift at the dumps' CL, taking the incompressible lift as `CL0 = CL beta` (`karman_tsien(CL0, M)`), against Prandtl-Glauert's `CL`:

| Mach | CL (Prandtl-Glauert) | CL0 = CL beta | Karman-Tsien CL | ratio |
| --- | --- | --- | --- | --- |
| 0.3 | 0.460280 | 0.439079 | 0.455452 | 0.989511 |
| 0.6 | 0.517979 | 0.414383 | 0.492470 | 0.950753 |
| 0.8 | 0.620208 | 0.372125 | 0.551766 | 0.889647 |

The rule lifts less than Prandtl-Glauert at positive lift, more so at higher Mach. With one polar table (two Reynolds numbers, cl from -0.8 to 1.5) on every section, switching the rule on changes the totals by:

| Mach | change in CL | change in CD |
| --- | --- | --- |
| 0.3 | -0.000024674 | -0.000038649 |
| 0.6 | -0.000114973 | -0.000129801 |
| 0.8 | -0.000231871 | -0.000148480 |

## Critical Mach outputs per command

Every command that names strips near or past their Korn critical Mach number takes `--kappa KAPPA` for the technology factor (default 0.87, `KAPPA_CONVENTIONAL`). With `--wave-drag KAPPA` the wave drag's kappa is used instead, and `--kappa` is refused next to it. Apart from `volar polars`, `--kappa` needs `--karman-tsien` (or `--critical-mach` on `volar solve` and `volar grid`). "Two lines" are the stderr lines above: the strips past the critical Mach number, then the strips within 0.05 below it. The last column says where the JSON holds `cdw`, the wave drag's share of CD (or, for `volar polars`, each strip's wave drag).

| Command | stderr | JSON | `cdw` with `--wave-drag` |
| --- | --- | --- | --- |
| `volar solve` | two lines per case | each case's `critical_mach_strips` and `near_critical_strips` (T1347, T1376) | each case's (T1412) |
| `volar trim` | two lines per case | as `volar solve` | as `volar solve` |
| `volar run` | two lines per case | as `volar solve` | as `volar solve` |
| `volar derivs` | two lines per case (T1381) | each case's two lists (T1386) | each case's (T1415) |
| `volar hinge` | two lines per case (T1381) | each case's two lists (T1386) | each case's (T1415) |
| `volar shear` | two lines per case (T1381) | each case's two lists (T1386) | each case's (T1415) |
| `volar loads` | two lines (T1381) | the two lists at the top (T1387) | at the top (T1417) |
| `volar grid` | one line for all states and one band line (T1374) | each row's two lists (T1370, T1375) | each row's (T1371) |
| `volar modes` | two lines per trimmed case (T1384) | each case's two lists (T1385) | each case's (T1418) |
| `volar response` | two lines for its trimmed case (T1384) | `--json` (T1296): the two lists at the top (T1391) | at the top (T1419) |
| `volar bode` | two lines for its trimmed case (T3054) | `--json` (T3054): the two lists at the top | at the top (T3054) |
| `volar locus` | two lines per trimmed case (T1384) | `--json` (T1392): the two lists at the top (T1393) | at the top (T1419) |
| `volar stall` | two lines at the largest CL (T2734) | the two lists at the top, at the largest CL (T2734) | none |
| `volar polars` | none | with `--critical-mach`, each row's `mcr` (and `cdw` with `--wave-drag`) and the top-level `kappa` (T1360, T1377); `--kappa` needs `--critical-mach` | with `--critical-mach`, each row's, per strip (T1360); each alpha's share (T1428) |

## Tests

The readers and writers: `xfoil_polar.rs`, `polar_csv.rs`, `polar_extend.rs`,
`polar_lookup.rs`, `polar_reynolds.rs`, `polar_mach.rs`, `polar_xfoil_csv.rs` (volar-io). The lookups and the
side file: `polar_cl_lookup.rs`, `polar_lookup_props.rs`, `span_polars.rs`, `polar_side.rs`, `polar_side_file.rs`, `polar_side_file_props.rs`,
`case_polars.rs`, `strip_reynolds.rs`. Solving and trimming:
`polar_drag.rs`, `polar_uncovered_cdcl.rs`, `section_moment.rs`, `polar_solve.rs`,
`case_polar_solve.rs`, `polar_trim.rs`, `case_polar_trim.rs`, `polar_clamps.rs`, `polar_batch.rs`, `polar_modes.rs`, `polar_swept.rs`, `polar_swept_side_file.rs`, `polar_span_swept.rs`, `polar_symmetry_warnings.rs`, `strip_polars.rs`, `polar_b737_example.rs`, `polar_loads.rs`, `korn_critical_mach.rs`, `karman_tsien.rs`, `polar_karman_tsien.rs`, and this page's own examples, `polar_doc_blocks.rs` (volar-aero).

Swept side files through the command line (volar-cli test
polars_swept_cli.rs, on b737 with one table on every section): `volar
solve` trims as the library's swept session, `volar grid` rows, `volar
modes` trims, `volar loads` viscous loads and the `--wave-drag` share equal
the swept session's to 1e-12, `volar polars` strips carry the normal Mach
number, and `volar check` and every JSON output name the sweep.
