# Section polars

VOLAR can take each section's profile drag and pitching moment from
measured or computed polars (for example XFOIL's) instead of AVL's
`CDCL` three-point drag curve. This is VOLAR's own feature (improvement
plan P1-P7). Nothing changes unless you ask for it: without polars every
solve and trim is AVL's, bit for bit.
The same polars can also make the wing stall:
[stall.md](stall.md).

What a strip does with its polar, the numbers behind it and the library's functions are on [a page of their own](polars-method.md).

## The polar files

A polar is one table per airfoil: the lift, drag and moment coefficient at each angle of attack, for one or more Reynolds and Mach numbers. VOLAR reads two kinds.

**A CSV file** of its own, with the header's names in any case and order. Other columns are ignored, and within one Reynolds and Mach number the angles (degrees) must increase from row to row:

```text
re,mach,alpha,cl,cd,cm
5e5,0,-4,-0.30,0.011,-0.020
5e5,0,8,0.90,0.016,-0.050
2e6,0,-4,-0.32,0.008,-0.025
2e6,0,8,0.95,0.012,-0.055
```

**XFOIL's own polar files**, as its `PACC` command saves them, with one Reynolds number each. To join several into one CSV see [below](#from-xfoil-to-a-side-file).

Between two rows, two Reynolds numbers or two Mach numbers a strip gets values in between. Past an edge it gets the edge's, and a line on stderr names the strip.

## Which section uses which polar: the side file

A text file `NAME.polars` beside `NAME.avl`, or any other given with `--polars FILE`, says which `SECTION` of which `SURFACE` has which polar:

```text
# surface, section (from 1), polar CSV (relative to this file)
Wing, 1, root.csv
Wing, 2, root.csv
Wing, 3, tip.csv
```

- The sections are counted from 1 in the order of the `.avl` file. One that isn't named has no polar: its strips keep the file's `CDCL` drag, or none.
- A surface's name may hold a comma (`Fin, large, 1, root.csv`), and so may a control's in a flap line; a polar file's name may not.
- The side file and its tables may be saved as UTF-8 (also as Excel's "CSV UTF-8", with its byte order mark) or as Latin-1, whatever the `.avl` file is ([non-ascii.md](non-ascii.md)).
- An XFOIL polar file can stand in a CSV's place, and several for one section with `;` between them: `Wing, 1, re3e5.pol; re1e6.pol`.
- `volar check NAME.avl` prints what each section got, or what is wrong in which line.

### Flaps

A line `flap CONTROL, 0 = up.csv; 10 = ten.csv; 20 = twenty.csv` gives a
control one polar per deflection (degrees, increasing), each with the same
rows of alpha, for the stall model (T1594, [stall.md](stall.md#flaps)).
`volar_aero::side_flaps::read_side_file_with_flaps` reads them with the other
lines, as a `FlapTable` per control, and `write_flap_line` writes one
(`side_flaps.rs`).
`volar stall`, `volar solve --decamber`, a sweep file's stall columns and
Python's `Prepared.stall` give
the strips the control moves the polar of their deflection, between the
table's by straight lines (T2727); a deflection outside the table stops with
the strip's name. `volar check` lists the tables, one line each. Every other
command refuses the lines, as `read_side_file` does, since its lookups have
no use for them, and so does a side file with the `swept` line below.

### Swept wings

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
- `volar grid`: each state of the sweep with the polars, one
  factorized setup per Mach number, taken to each reference point.
- `volar sweep`, with `polars` in the sweep file (its columns `stall_margin`
  and `stalled_strips` tell where the stall starts): each point as `volar trim
  --polars` solves it, the sensitivities and mesh errors with the polars too (T3413;
  [sweep.md](sweep.md)). A point costs its trim and nothing
  more: the clamped strips and the wave drag's share come from the trim's last
  solve (T3620, `sweep_polar_count.rs`).
- `volar polars`: every strip's polar over an alpha sweep about a run
  case's state (its Reynolds and Mach number, cl, cd and cm, and its
  table's cd and cm at that cl; a case that needs trim is trimmed with the
  file's own drag, or with the polars, as `volar trim --polars` does it,
  with `--trim-with-polars`), as CSV or JSON, and with `--parquet FILE`
  as a Parquet file too (`strip` an integer, the rest doubles, null where
  the CSV's cell is empty).
- `volar replay`: OPER's `X` and `XX` and MODE take them, as with the `O`
  menu's `PO` on from the start (T3771).
- `volar stall`: the lift curve past stall, every strip decambered onto its
  polar (see [stall.md](stall.md)); it needs polars with rows
  past their largest lift, such as `stall.polars` below.
- `volar check`: the side file's sections and tables, the strips no section
  covers, and every line it refuses with its reason (T3068). The commands
  that solve stop at the first. It also warns of a polar whose lift around
  zero lift rises over three times as fast as a thin airfoil's, or less than a
  third as fast (`polar_doubt.rs`): its angles may be in radians, or its drag in
  the lift's column. Likewise of one whose least drag is over 0.1 or under a
  laminar flat plate's: it may be in drag counts or percent. The commands that
  solve name such a file on stderr (not with `-q`), and the editor marks its
  name with the same words, and a polar with a moment at zero lift on a surface
  in the plane of symmetry too (T4044). A quick fix there puts in the polar of
  a symmetric section, where the side file names one on another line (T4045).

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
What these notes mean: https://github.com/KAISHI0424/VOLAR/blob/main/docs/model-notes.md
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

## Critical Mach outputs per command

Every command that names strips near or past their Korn critical Mach number takes `--kappa KAPPA` for the technology factor (default 0.87, `KAPPA_CONVENTIONAL`). With `--wave-drag KAPPA` the wave drag's kappa is used instead, and `--kappa` is refused next to it. Apart from `volar polars`, `--kappa` needs `--karman-tsien` (or `--critical-mach` on `volar solve` and `volar grid`). "Two lines" are the stderr lines of [the Karman-Tsien option](polars-method.md#karman-tsien-correction-volar_aerocompress-an-option): the strips past the critical Mach number, then the strips within 0.05 below it. The last column says where the JSON holds `cdw`, the wave drag's share of CD (or, for `volar polars`, each strip's wave drag).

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
