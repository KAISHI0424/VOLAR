# `volar` command-line reference

<!-- Generated from the program's own argument definitions by
     `cargo run -p volar-xtask -- cli-docs docs/cli.md`; do not edit by hand. -->

VOLAR (VOrtex LAttice in Rust): a port of MIT's AVL (Drela and Youngren)

Usage: `volar <COMMAND>`

| Command | What it does |
|---------|--------------|
| [`volar check`](#volar-check) | Load a configuration (.avl) as AVL does and report its problems |
| [`volar mass`](#volar-mass) | Print the mass summary of a mass file (.mass), as AVL's MASS command does |
| [`volar fmt`](#volar-fmt) | Print a configuration (.avl) rewritten in VOLAR's layout (every value AVL reads is kept; comments and spacing are not) |
| [`volar runcases`](#volar-runcases) | List the run cases of a run-case file (.run) as AVL reads them, in the layout AVL saves them in (OPER, S) |
| [`volar stl`](#volar-stl) | Write the surfaces (with airfoil thickness) and bodies of a configuration (.avl) as one STL, OBJ or VTK file, a named solid each |
| [`volar diff-mrf`](#volar-diff-mrf) | Compare two MRF files (AVL's machine-readable output) as VOLAR's tests do: equal text and layout, numbers within a tolerance |
| [`volar compare`](#volar-compare) | Compare the results of two `volar solve --json` files, such as two versions of an airplane's: each number of both and its change; or two tables of `volar grid` or `volar sweep` at the same inputs: each output's largest change and its row |
| [`volar solve`](#volar-solve) | Run one run case of a configuration (.avl, with the .run file beside it) and print AVL's total forces (the FT listing) |
| [`volar derivs`](#volar-derivs) | Run one run case of a configuration and print AVL's total forces and stability-axis derivatives (the ST listing), or the geometry-axis derivatives (SB) with --body |
| [`volar hinge`](#volar-hinge) | Run one run case of a configuration and print AVL's control hinge moment table (the HM listing) |
| [`volar modes`](#volar-modes) | Trim every run case of a configuration as AVL's session does before its MODE menu, and print the eigenvalues of each case's dynamics as AVL's eigenvalue file (eig.txt) holds them |
| [`volar trim`](#volar-trim) | Trim one run case of a configuration with AVL's Newton loop (EXEC, as OPER's X command does, also for a case that needs no trim) and print its iteration listing and the total forces (FT) |
| [`volar shear`](#volar-shear) | Run one run case of a configuration and print AVL's shear force and bending moment along the span of each surface (the VM listing) |
| [`volar run`](#volar-run) | Run every run case of a run-case file (.run) on its configuration and print AVL's total forces (FT) of each, as `volar solve --case all --run FILE` does (cases whose trim fails are named on stderr) |
| [`volar loads`](#volar-loads) | Write the aerodynamic load of every vortex, strip drag polar and body segment of a run case's solved (or trimmed) state as CSV, for a structural model (see docs/loads.md) |
| [`volar survey`](#volar-survey) | Print the flow's velocity at points off the configuration for a run case's solved (or trimmed) state, as AVL's OB menu lists its off-body flow survey: the velocity over the freestream speed, its size, the Mach number, the flow angles and the pressure coefficient |
| [`volar pressures`](#volar-pressures) | Print the pressure coefficients on the wing's real upper and lower surfaces for a run case's solved (or trimmed) state, as AVL's CPOM finds them: each vortex element's load, half on either side, and the pressure from the airfoil's thickness |
| [`volar grid`](#volar-grid) | Solve a full-factorial grid of states about a run case's state (a VOLAR addition): every combination of the --vary values, as a CSV table of the inputs (angles in radians), forces, moments and Trefftz-plane values |
| [`volar response`](#volar-response) | Print the time history of a run case's linear dynamics (the state-space system `volar modes` uses, about the case trimmed as AVL's session does) after a control step or doublet, or a step gust, from rest, as CSV: the time, then the twelve states |
| [`volar bode`](#volar-bode) | Print how a run case's linear dynamics (the state-space system `volar modes` uses, about the case trimmed as AVL's session does) answer a sine of a control or of the air, as CSV: the frequency (rad/s), then the gain and the phase (degrees) of each of the twelve states (a VOLAR addition) |
| [`volar locus`](#volar-locus) | Print the root locus of a run case (a VOLAR addition): the eigenvalues of its dynamics (as `volar modes` builds them) over a sweep of the flight speed, the mass, the center of gravity or a damper's gain, each mode followed from row to row, one column pair (real, imaginary) per mode |
| [`volar polars`](#volar-polars) | Write each strip's polar over an alpha sweep (a VOLAR addition): the run case's state solved with the section polars beside the .avl file (NAME.polars) at each alpha, every strip's Reynolds and Mach number, alpha, cl, cd and cm with its table's cd and cm at that cl, as CSV |
| [`volar stall`](#volar-stall) | The lift curve past stall (a VOLAR addition, docs/stall.md): every strip's lift held to its section polar by decambering, at each angle of attack in turn, as CSV: alpha, CL, the lattice's own CL, the profile drag, the pitching moment and the count of stalled strips |
| [`volar sweep`](#volar-sweep) | Run a sweep file (a VOLAR addition, docs/sweep.md): every point of its parameters (run-case values, controls, design variables and model paths such as WING.section2.chord) solved about its base run case, as CSV: the parameters, the output columns and an error column |
| [`volar replay`](#volar-replay) | Feed an AVL keystroke file (what one types after starting avl FILE) through VOLAR's replays of AVL's OPER and MODE menus and print their terminal text (a VOLAR addition); a command VOLAR does not replay stops it with exit code 2 |
| [`volar airfoil`](#volar-airfoil) | Write a NACA 4- or 5-digit airfoil's coordinates, for an AFILE line of a .avl file (AVL's own NACA line knows 4 digits only) (a VOLAR addition) |
| [`volar completions`](#volar-completions) | Print a completion script for a shell: volar's subcommands, options and their values, and the controls, design variables, surfaces, run cases and sweep columns of the files on the line (docs/cli-recipes.md has the lines that install it) |

## Warnings and `-q`

These commands print the warnings of the files they read (the `.avl` file and, where they read one, the `.run` file) on stderr, and where they solve with `--polars` (all but `volar polars`, `volar fmt` and `volar stl`) the side file's warnings about polars that would roll and yaw a symmetric airplane: `volar fmt`, `volar stl`, `volar solve`, `volar derivs`, `volar hinge`, `volar modes`, `volar trim`, `volar shear`, `volar run`, `volar loads`, `volar survey`, `volar pressures`, `volar grid`, `volar response`, `volar bode`, `volar locus`, `volar polars`, `volar stall`, `volar sweep`. Those that solve also note each surface without vortex elements (`Nchordwise` below 1), whose loads are all 0 (T3114), and an `Sref` or `Bref` of half the wing or of other units, by which every coefficient is divided (T4054), and those that fly a run case the lines it leaves out though the `.avl` file gives the value, such as `X_cg` (T3322). Their `-q, --quiet` leaves out only those lines. Errors, the solve's own warnings (such as polar lookups past a table's edges) and other notes still print, and standard output, text or `--json`, is the same byte for byte with or without `-q`.

## Files to read and to write

`-` is standard input where the tables below say so: for a file that needs no other beside it, and for a table, a list of points or a state that another command prints (`volar grid wing.avl --vary alpha=0:8:9 | volar sweep --summary -`). Every other file to read needs a name (T3589, T3590).

What a command prints goes to standard output unless `-o, --output` names a file (`volar stl` always writes a file). `-` is not a name for standard output there: every option that writes a file or a folder refuses it, and `./-` names a file `-` (T3584). What each does with a file that is there already is in [the exit codes' page](cli-exit-codes.md#files-that-exist-already).

## Run cases

`--case N` is the case of that number in the `.run` file, from 1. `volar solve`, `volar derivs`, `volar hinge`, `volar trim`, `volar shear`, `volar loads`, `volar survey`, `volar pressures` and `volar polars` take `all` or a list such as `1,3` or `2-4` as well, and do case 1 without the option; `volar runcases` and `volar modes` do every case without it. A case whose trim fails is named on stderr, the others are done, and the exit code is 1.

One case at a time is for `volar grid`, `volar response`, `volar bode`, `volar locus` and `volar stall`: each works about the state of one case, many angles, speeds or times to a case. For several, run them in turn, such as `for n in 1 2 3; do volar stall wing.avl --case $n --alpha 0:20:21 -o stall$n.csv; done` (in PowerShell `foreach ($n in 1..3) { volar stall wing.avl --case $n --alpha 0:20:21 -o "stall$n.csv" }`, at Windows' Command Prompt `for %n in (1 2 3) do volar stall wing.avl --case %n --alpha 0:20:21 -o stall%n.csv`); one that can't be trimmed then leaves the others alone too. `volar compare` compares every case that both files have, or the one that `--case` names.

`volar run` and `volar check --solve` do every case of the file, a sweep file names its own ([`case = 2`](sweep.md)), and `volar replay` goes by the keys that pick one in AVL.

## `volar check`

Load a configuration (.avl) as AVL does and report its problems

Usage: `volar check [OPTIONS] <FILE>...`

| Argument | Meaning |
|----------|---------|
| `<FILE>` | The .avl file, or - to read it from standard input (AFILE and BFILE files are then found from the current folder); a .toml sweep file gets the checks `volar sweep` makes before solving, and takes no other option but --json. Several files are checked in turn, each under a line with its name, and the exit code is the worst of theirs |

| Option | Value | Default | Meaning |
|--------|-------|---------|---------|
| `--json` |  |  | Print the result as one JSON object, or for several files an array of them (see docs/cli-json.md) |
| `--controls` |  |  | After the report, print AVL's variable/constraint table with the D1 ... Dn control variables, as OPER first shows it (with --json: a "controls" list) |
| `--designs` |  |  | After the report, list each DESIGN line: its design variable, surface, section and weight (with --json: a "designs_used" list) |
| `--airfoils` |  |  | After the report, list each section's airfoil: its NACA number or file, and its largest thickness and camber with their places along the chord (with --json: an "airfoils" list) |
| `--limits` |  |  | After the report, print the file's counts against AVL 3.52's array limits (with --json: a "limits" list) |
| `--names` |  |  | Before the report, list the surfaces and bodies (and their YDUPLICATE images) as AVL's LOAD prints them ("Building surface: ..."); text output only |
| `--solve` |  |  | Then also solve every run case as `volar solve --case all` does (trimmed from a fresh session) and report a failed trim (exit code 1) or a solver warning as a diagnostic line, with a summary line (text output only) |
| `--polars` | `<FILE>` |  | Also check a section-polar side file against the .avl file (its lines and polar CSVs, as volar solve --polars reads them): every line that is refused as a diagnostic line (exit code 1), else how many sections have a polar and each section's table; with --solve the run cases are solved with the polars (swept when the side file has the swept line, which the summary line then names); with --json, a polars object; for one .avl file [default: NAME.polars beside the .avl file, if any] |
| `--avl-text` |  |  | Print the text AVL 3.52 prints while it loads the file, byte for byte, instead of the report, to compare with AVL's screen (exit code 2 for a file whose text VOLAR does not have in full); for one .avl file |

## `volar mass`

Print the mass summary of a mass file (.mass), as AVL's MASS command does

Usage: `volar mass [OPTIONS] <FILE>`

| Argument | Meaning |
|----------|---------|
| `<FILE>` | The .mass file, or - to read it from standard input |

| Option | Value | Default | Meaning |
|--------|-------|---------|---------|
| `--avl` | `<AVL>` |  | The .avl file whose reference point (Xref Yref Zref) the summary prints [default: NAME.avl beside the mass file NAME.mass, if any] |
| `--json` |  |  | Print the summary as one JSON object (see docs/cli-json.md) |
| `--apparent` |  |  | Also print the apparent mass and inertia of the air around the .avl file's configuration after the summary, as AVL's start-up does; with --json, `apparent`, with each surface's share |
| `--by-surface` |  |  | With --apparent: also print each surface's share of it in percent, and all of it over the airplane's own mass and inertia (VOLAR's own; an image counts with its surface) |

## `volar fmt`

Print a configuration (.avl) rewritten in VOLAR's layout (every value AVL reads is kept; comments and spacing are not)

Usage: `volar fmt [OPTIONS] <FILE>`

| Argument | Meaning |
|----------|---------|
| `<FILE>` | The .avl file, or - to read it from standard input (AFILE and BFILE files are then found from the current folder) |

| Option | Value | Default | Meaning |
|--------|-------|---------|---------|
| `--check` |  |  | Print nothing but whether the file would change; exit code 1 if it would |
| `--write` |  |  | Rewrite the file in place, first saving the original as FILE.bak (refused if that exists); an unchanged file is left alone |
| `-q`, `--quiet` |  |  | Leave out the .avl and .run files' warnings on stderr (errors are still printed) |

## `volar runcases`

List the run cases of a run-case file (.run) as AVL reads them, in the layout AVL saves them in (OPER, S)

Usage: `volar runcases [OPTIONS] <FILE>`

| Argument | Meaning |
|----------|---------|
| `<FILE>` | The .run file, or - to read it from standard input (which needs --avl) |

| Option | Value | Default | Meaning |
|--------|-------|---------|---------|
| `--avl` | `<AVL>` |  | The .avl file whose controls the run cases name [default: NAME.avl for the run-case file NAME.run] |
| `--json` |  |  | Print the run cases as one JSON object (see docs/cli-json.md) |
| `--needs-trim` |  |  | Also note on stderr each run case that needs trim, with the constraints that drive its variables (JSON always lists them) |
| `--mset` |  |  | Print them as AVL's MSET 0 changes them: with the mass, inertias, center of gravity, density and gravity of the .mass file beside the .avl file in every case, as a new .run file to save |
| `--case` | `<N\|all>` | `all` | The run cases to print, from 1, or all (the default), or a list of cases and ranges such as 1,3 or 2-4 |

## `volar stl`

Write the surfaces (with airfoil thickness) and bodies of a configuration (.avl) as one STL, OBJ or VTK file, a named solid each

Usage: `volar stl [OPTIONS] <FILE>`

| Argument | Meaning |
|----------|---------|
| `<FILE>` | The .avl file |

| Option | Value | Default | Meaning |
|--------|-------|---------|---------|
| `-o`, `--output` | `<OUT>` |  | The file to write [default: FILE with the format's extension] |
| `--format` | `stl, obj, vtk` | `stl` | The file format: stl, obj (Wavefront OBJ, a group per solid) or vtk (VTK legacy PolyData for ParaView, a solid_id per cell) |
| `--ascii` |  |  | Write ASCII STL (a `solid NAME` block per solid, numbers that read back exactly) instead of binary |
| `--chord-points` | `<N>` |  | Resample every wing section to N points along the chord, on each of the upper and lower surfaces (cosine spacing, dense at the edges) [default: each airfoil's own points] |
| `--sharp-te` | `<FRACTION>` |  | Close every blunt trailing edge whose gap is at most FRACTION of the chord (both edge points move to their midpoint), so the thin edge strip of sliver triangles goes away [default: keep every edge as the airfoil gives it] |
| `--flat-thickness` | `<FRACTION>` |  | Give sections that have no thickness (no airfoil in the .avl file, or only a camber line) the thickness of a NACA 4-digit section, FRACTION of the chord at its thickest, so flat tails and fins are written too [default: leave such surfaces out] |
| `--skip` | `<NAME>` |  | Leave out the surface or body NAME (as the .avl file names it, in any case) and its YDUPLICATE image; may be given again |
| `--body-points` | `<N>` | `24` | Points around each body ring |
| `--scale` | `<K\|m>` |  | Multiply every coordinate by K, or give m to convert to metres with the Lunit of FILE's .mass file (FILE with the extension .mass; units m, cm, mm, ft, in) |
| `--info` |  |  | Also print each solid's triangle count, area, enclosed volume, bounding box, shortest and longest triangle edge, thinnest section and longest edge at a wing's nose (after any scaling) and each section's airfoil on stderr, and name the pairs of solids that overlap |
| `--json` |  |  | With --info, print it all, the notes and the warnings too, as one JSON object on standard output instead |
| `-q`, `--quiet` |  |  | Leave out the .avl and .run files' warnings on stderr (errors are still printed) |

## `volar diff-mrf`

Compare two MRF files (AVL's machine-readable output) as VOLAR's tests do: equal text and layout, numbers within a tolerance

Usage: `volar diff-mrf [OPTIONS] <A> <B>`

| Argument | Meaning |
|----------|---------|
| `<A>` | The MRF file to check |
| `<B>` | The reference MRF file (AVL's, for instance) |

| Option | Value | Default | Meaning |
|--------|-------|---------|---------|
| `--tol` | `<X>` | `0.000001` | The largest difference allowed between two numbers, relative to the largest number on B's line (at least 1) |

## `volar compare`

Compare the results of two `volar solve --json` files, such as two versions of an airplane's: each number of both and its change; or two tables of `volar grid` or `volar sweep` at the same inputs: each output's largest change and its row

Usage: `volar compare [OPTIONS] <FIRST> <SECOND>`

| Argument | Meaning |
|----------|---------|
| `<FIRST>` | The file whose changes are shown |
| `<SECOND>` | The file it is compared with |

| Option | Value | Default | Meaning |
|--------|-------|---------|---------|
| `--case` | `<N>` |  | Compare this run case only (without it, every case that both files have; two files of one case each are compared whatever its number); not for tables |
| `--strips` |  |  | Print each strip's coefficients too, strips matched by their place on the surface; not for tables |
| `--changed` |  |  | Leave out every line whose two numbers are the same as printed |
| `--json` |  |  | Print the comparison as JSON, at full precision |
| `-o`, `--output` | `<FILE>` |  | Write two tables' differences to this CSV file too: the inputs, then for every output of both the first's number minus the second's in each row; an existing file is refused unless --force |
| `--force` |  |  | Replace an existing --output file |

## `volar solve`

Run one run case of a configuration (.avl, with the .run file beside it) and print AVL's total forces (the FT listing)

Usage: `volar solve [OPTIONS] <FILE>`

| Argument | Meaning |
|----------|---------|
| `<FILE>` | The .avl file |

| Option | Value | Default | Meaning |
|--------|-------|---------|---------|
| `--case` | `<N\|all>` | `1` | The run case to run, from 1 (without a .run file, AVL's one default case), or all: every run case in order, skipping (and naming) those whose trim fails; or a list of cases and ranges such as 1,3 or 2-4, run in that order |
| `--run` | `<FILE>` |  | Read the run cases from this .run file instead of the one beside the .avl file |
| `--mass` | `<FILE>` |  | Read the mass, inertia, gravity, density and units from this .mass file instead of the one beside the .avl file |
| `--alpha` | `<DEG>` |  | Set alpha directly to this angle (degrees), as a .run file's `alpha -> alpha = DEG` line does |
| `--beta` | `<DEG>` |  | Set beta directly to this angle (degrees) |
| `--mach` | `<M>` |  | Use this Mach number instead of the run case's |
| `--control` | `<NAME=DEG>` |  | Set a control's deflection directly (degrees); may be given once per control |
| `--trailing-legs` |  |  | Count the forces on the vortices' trailing legs along the surfaces too (AVL's option T in OPER's O menu, off there as here); a note on stderr says so, since AVL's listings have no line for it |
| `--no-profile-drag` |  |  | Leave out the strips' profile drag, the .avl file's CDCL polars (AVL's option V switched off); the run case's CDo stays |
| `--body-velocity` |  |  | Let the bound legs see the bodies' velocity as well as the vortices' (AVL's option N); without bodies nothing changes |
| `--design` | `<NAME=VAL>` |  | Set a design variable (AVL's DELDES, which the geometry's ADES/DESIGN lines scale) for the solve; may be given once per design variable (they are zero otherwise, as in AVL) |
| `--polars` | `<FILE>` |  | Take each strip's profile drag and section moment from section polar tables instead of the .avl file's CDCL (VOLAR's own): FILE has one `surface, section, polar.csv` line per section with a polar, the CSV paths relative to FILE; the strips' Reynolds numbers come from the run case's velocity and its density's ISA altitude. Strips read past a table's edge are named on stderr. Run cases that need trim are trimmed with the polars |
| `--karman-tsien` |  |  | With --polars: the polar tables were measured at Mach 0; read them with the Karman-Tsien rule at the case's Mach number (each strip's cl taken back to Mach 0, cm corrected; VOLAR's own) |
| `--wave-drag` | `<KAPPA>` |  | With --polars: add Lock's wave drag, 20 (M - M_cr)^4 above each strip's Korn critical Mach number (its cl, thickness ratio and quarter-chord sweep), to its profile drag; KAPPA is Korn's technology factor, 0.87 for a conventional section and 0.95 for a supercritical one (VOLAR's own); with --json, cdw is its share of CD |
| `--kappa` | `<KAPPA>` |  | With --karman-tsien or --critical-mach: the technology factor of the critical Mach checks (the warnings, the table and the JSON's strip lists) without --wave-drag (default 0.87, a conventional section; VOLAR's own) |
| `--critical-mach` |  |  | Also print each strip's critical Mach number from Korn's equation (its cl, thickness ratio and quarter-chord sweep, a conventional section or --kappa's or --wave-drag's factor; VOLAR's own), marking the strips past it and those within 0.05 below it; with --json, each strip gains "t_c", "sweep" and "mcr" |
| `--decamber` |  |  | Also print which strips stall (VOLAR's own): each strip's lift by decambering onto its section polar, its effective angle, its section's stall angle and the margin left; the other listings stay the lattice's (see docs/decambering.md); with --json, each case's `decambered` |
| `--extend-polars` |  |  | With --decamber: carry every section polar that ends past stall on to 90 degrees, as `volar stall --extend-polars` does, so that a strip past its table's last row has a margin too; the other listings read the tables as they are, a line on stderr says from which angles the polars are made up, and the block's last line how many strips see such an angle; with --json, extended_polars and each decambered's made_up |
| `--convergence` |  |  | Also print how far CL and CDind are from their values on an endlessly fine mesh, estimated (Richardson) by solving each case's state once more with twice the vortices along the chord and the span (VOLAR's own; a setup of four times the vortices); with --json, each case's `convergence`; with --polars, that mesh's strips take the polars too |
| `--whole-angles` |  |  | Also print each case's totals with its controls (and design variables) turned by their whole angles, beside AVL's, which takes each deflection as a straight-line change (VOLAR's own; the state is held, so a trimmed case shows what is left of its moments, and `volar trim --whole-angles` trims it again; see docs/trim.md); with --json, each case's `whole_angles`; with --polars, both take the polars, and with --decamber the strips that stall come for both too |
| `--surfaces` |  |  | Also print the forces of each surface (AVL's FN listing) |
| `--strips` |  |  | Also print the forces of each strip (AVL's FS listing) |
| `--elements` | `<VALUES>` |  | Also print the vortex strengths and loads of each element (AVL's FE listing); with --json, each strip gains its vortices' Delta Cp as "dcp" and their places along the chord as "x_c", and with --elements=gamma,force also their circulations over the flight speed as "gamma" and their forces [x, y, z] per unit dynamic pressure in geometry axes as "force". --elements=normalwash prints instead what the flow at each surface behind another one comes from (each other surface, the bodies, the flight speed, the controls), as angles: a tail's downwash; with --json, that flow through each control point. With --json, --elements=pressure gives each strip the pressure coefficients of volar pressures on the lower and the upper side of its panels |
| `--bodies` |  |  | Also print the forces of each body (AVL's FB listing) |
| `--json` |  |  | Print the state, total forces, and each surface's and strip's forces as one JSON object instead (see docs/cli-json.md) |
| `--mrf` | `<DIR>` |  | Also write AVL's machine-readable files of each solved case (ft-N.txt, st-N.txt, sb-N.txt, sm-N.txt, fn-N.txt and fs-N.txt for run case N) into this folder, made if missing |
| `--trace` |  |  | Before the totals of a run case that needs trim, print AVL's listing of its Newton steps (iteration, the change of each variable) |
| `--timing` |  |  | Print on stderr how long each stage of each run case took: the setup (AIC, LU, unit solutions, velocity matrices) and the solve at the state (GAMSUM, VELSUM, forces), or EXEC's whole trim, then the listings and the case's total; a run case at the last one's Mach number and reference point takes its setup, and its line says so |
| `--listing` | `ft, st, sm, sb, fn, fs, fsb, fe, fb, hm, cn, vm` |  | Print this listing of each solved case instead of the default ones, as AVL's command of that name writes it (ST, SM and SB start with the totals); may be given more than once, printed in the order given |
| `-o`, `--output` | `<FILE>` |  | Write the listing (or JSON) to this file instead of stdout; an existing file is refused unless --force |
| `--force` |  |  | Replace existing --output and --mrf files |
| `-q`, `--quiet` |  |  | Leave out the .avl and .run files' warnings on stderr (errors are still printed) |

## `volar derivs`

Run one run case of a configuration and print AVL's total forces and stability-axis derivatives (the ST listing), or the geometry-axis derivatives (SB) with --body

Usage: `volar derivs [OPTIONS] <FILE>`

| Argument | Meaning |
|----------|---------|
| `<FILE>` | The .avl file |

| Option | Value | Default | Meaning |
|--------|-------|---------|---------|
| `--case` | `<N\|all>` | `1` | The run case to run, from 1 (without a .run file, AVL's one default case), or all: every run case in order, skipping (and naming) those whose trim fails; or a list of cases and ranges such as 1,3 or 2-4, run in that order |
| `--run` | `<FILE>` |  | Read the run cases from this .run file instead of the one beside the .avl file |
| `--mass` | `<FILE>` |  | Read the mass, inertia, gravity, density and units from this .mass file instead of the one beside the .avl file |
| `--alpha` | `<DEG>` |  | Set alpha directly to this angle (degrees) |
| `--beta` | `<DEG>` |  | Set beta directly to this angle (degrees) |
| `--mach` | `<M>` |  | Use this Mach number instead of the run case's |
| `--roll-rate` | `<P>` |  | Set the roll rate p'b/2V (stability axes) directly, as a .run file's `pb/2V -> pb/2V = P` line does (a run case of a .run file) |
| `--pitch-rate` | `<Q>` |  | Set the pitch rate qc/2V directly, as a .run file's `qc/2V -> qc/2V = Q` line does (a run case of a .run file) |
| `--yaw-rate` | `<R>` |  | Set the yaw rate r'b/2V (stability axes) directly, as a .run file's `rb/2V -> rb/2V = R` line does (a run case of a .run file) |
| `--control` | `<NAME=DEG>` |  | Set a control's deflection directly (degrees); may be given once per control |
| `--state-from` | `<FILE>` |  | Run at the state that `volar trim --json` wrote to this file for the --case (one case): its alpha, beta, nonzero rates p'b/2V, qc/2V, r'b/2V and every control deflection, as the options of those names set them; - reads it from standard input |
| `--static-margin` | `<PERCENT>` |  | Put the center of gravity where the trim has this static margin, in percent of Cref ahead of its neutral point (negative: behind it); each run case gets its own place |
| `--cl` | `<X>` |  | Trim alpha to this lift coefficient (CL) instead of the run case's alpha constraint |
| `--velocity` | `<V>` |  | Trim for level flight at this velocity (in the .mass file's units), as OPER's C1 menu does after V: the CL from the run case's mass, gravity and density, the rates zero (a run case of a .run file) |
| `--load-factor` | `<N>` |  | Trim for a pull-up from level flight with the lift at N times the weight (below 1 a push-over), wings level: the CL is N times that of level flight and the pitch rate (N - 1) g / V, at --velocity or the run case's speed (VOLAR's own; AVL's C2 menu turns at N g / V, a loop without the weight) |
| `--cm-zero` | `<CONTROL>` |  | Trim this control to zero pitching moment (Cm), as a .run line `NAME -> Cm pitchmom = 0` does; may be given once per control |
| `--roll-zero` | `<CONTROL>` |  | Trim this control to zero rolling moment (Cl), as a .run line `NAME -> Cl roll mom = 0` does; may be given once per control |
| `--yaw-zero` | `<CONTROL>` |  | Trim this control to zero yawing moment (Cn), as a .run line `NAME -> Cn yaw mom = 0` does; may be given once per control |
| `--cg` | `<X>` |  | Put the center of gravity at this x (in the .avl file's lengths), as the run case's X_cg does, and trim there; the mass and the inertia stay |
| `--trailing-legs` |  |  | Count the forces on the vortices' trailing legs along the surfaces too (AVL's option T in OPER's O menu, off there as here); a note on stderr says so, since AVL's listings have no line for it |
| `--no-profile-drag` |  |  | Leave out the strips' profile drag, the .avl file's CDCL polars (AVL's option V switched off); the run case's CDo stays |
| `--body-velocity` |  |  | Let the bound legs see the bodies' velocity as well as the vortices' (AVL's option N); without bodies nothing changes |
| `--design` | `<NAME=VAL>` |  | Set a design variable (AVL's DELDES, which the geometry's ADES/DESIGN lines scale) for the solve; may be given once per design variable (they are zero otherwise, as in AVL) |
| `--body` |  |  | Print the geometry-axis derivatives (AVL's SB listing) instead of the stability-axis ones (ST) |
| `--mixed` |  |  | Print the stability-axis forces with body-axis moments (AVL's SM listing) instead of the stability-axis derivatives (ST) |
| `--by-surface` |  |  | Also print what each surface (with its mirror image) and each body adds to every derivative, a table per coefficient, and how far it moves the neutral point (VOLAR's own; with --json, each case's by_surface list) |
| `--per-g` | `<V>` |  | Also print how many degrees each control turns for one g more in a pull-up, and the maneuver point, the place of the center of gravity where it needs no turn, from this state's derivatives and the run case's mass and speed, or at the speed V, with a trim for another speed that --state-from reads (VOLAR's own; with --json, each case's per_g object) |
| `--wake-cores` |  |  | Where the vortex cores of a surface's wake reach another surface (the note of volar check), also solve each case without cores, as with a `CORE` line of 0 0, and print its neutral point and static margin beside the listing's: how far a finer mesh can still move them (VOLAR's own; with --json, each case's wake_cores object) |
| `--trefftz-slopes` |  |  | With both symmetry planes on (iYsym and iZsym), also print the slopes of CDff and e with each control and design variable as CDff and e really change: AVL's listing has them wrong there (the note of volar check). Refused for a file with one plane or none, whose listed slopes are right (VOLAR's own; with --json, each case's trefftz_slopes object) |
| `--alpha-dot` |  |  | Also print VOLAR's alpha-dot and beta-dot derivatives (CL, CY, CD, Cl', Cm, Cn' per alpha-dot Cref/2V and per beta-dot Bref/2V, from the lagged wake; not in AVL) after the ST listing, as OPER's ST prints them with the O menu's AD switch on (with --json, each case's alpha_dot object) |
| `--lag` | `x, along` | `x` | How --alpha-dot measures the wake lag: x (Etkin's tail lag, the default) or along the freestream at the case's alpha and beta |
| `--lag-pairs` | `<UP:DOWN,...>` |  | With --alpha-dot: lag these surfaces behind those, by name (UPSTREAM:DOWNSTREAM, comma-separated, each name's YDUPLICATE image included), whatever their COMPONENTs, instead of every surface behind those of other components (lags in x; VOLAR's own) |
| `--mrf` | `<FILE>` |  | Also write AVL's machine-readable file of the listing printed (ST, SB or SM) into this file (with --case all, every case's in order) |
| `--polars` | `<FILE>` |  | Solve (and trim) with each strip's profile drag and section moment from section polar tables instead of the .avl file's CDCL (VOLAR's own), as volar solve --polars reads them |
| `--karman-tsien` |  |  | With --polars: the polar tables were measured at Mach 0; read them with the Karman-Tsien rule at the case's Mach number (each strip's cl taken back to Mach 0, cm corrected; VOLAR's own) |
| `--wave-drag` | `<KAPPA>` |  | Add Lock's wave drag, 20 (M - M_cr)^4 above each strip's Korn critical Mach number, to its profile drag (with --polars); KAPPA is Korn's technology factor, 0.87 conventional, 0.95 supercritical (VOLAR's own); with --json, cdw is its share of CD |
| `--kappa` | `<KAPPA>` |  | With --karman-tsien: the technology factor of the critical Mach checks (the warnings and the JSON's strip lists) without --wave-drag (default 0.87, a conventional section; VOLAR's own) |
| `--json` |  |  | Print the derivatives of each case as one JSON object instead (see docs/cli-json.md) |
| `-o`, `--output` | `<FILE>` |  | Write the listing (or JSON) to this file instead of stdout; an existing file is refused unless --force |
| `--force` |  |  | Replace existing --output and --mrf files |
| `-q`, `--quiet` |  |  | Leave out the .avl and .run files' warnings on stderr (errors are still printed) |

## `volar hinge`

Run one run case of a configuration and print AVL's control hinge moment table (the HM listing)

Usage: `volar hinge [OPTIONS] <FILE>`

| Argument | Meaning |
|----------|---------|
| `<FILE>` | The .avl file |

| Option | Value | Default | Meaning |
|--------|-------|---------|---------|
| `--case` | `<N\|all>` | `1` | The run case to run, from 1 (without a .run file, AVL's one default case), or all: every run case in order, skipping (and naming) those whose trim fails; or a list of cases and ranges such as 1,3 or 2-4, run in that order |
| `--run` | `<FILE>` |  | Read the run cases from this .run file instead of the one beside the .avl file |
| `--mass` | `<FILE>` |  | Read the mass, inertia, gravity, density and units from this .mass file instead of the one beside the .avl file |
| `--alpha` | `<DEG>` |  | Set alpha directly to this angle (degrees) |
| `--beta` | `<DEG>` |  | Set beta directly to this angle (degrees) |
| `--mach` | `<M>` |  | Use this Mach number instead of the run case's |
| `--control` | `<NAME=DEG>` |  | Set a control's deflection directly (degrees); may be given once per control |
| `--cl` | `<X>` |  | Trim alpha to this lift coefficient (CL) instead of the run case's alpha constraint |
| `--velocity` | `<V>` |  | Trim for level flight at this velocity (in the .mass file's units), as OPER's C1 menu does after V: the CL from the run case's mass, gravity and density, the rates zero (a run case of a .run file) |
| `--load-factor` | `<N>` |  | Trim for a pull-up from level flight with the lift at N times the weight (below 1 a push-over), wings level: the CL is N times that of level flight and the pitch rate (N - 1) g / V, at --velocity or the run case's speed (VOLAR's own; AVL's C2 menu turns at N g / V, a loop without the weight) |
| `--cm-zero` | `<CONTROL>` |  | Trim this control to zero pitching moment (Cm), as a .run line `NAME -> Cm pitchmom = 0` does; may be given once per control |
| `--roll-zero` | `<CONTROL>` |  | Trim this control to zero rolling moment (Cl), as a .run line `NAME -> Cl roll mom = 0` does; may be given once per control |
| `--yaw-zero` | `<CONTROL>` |  | Trim this control to zero yawing moment (Cn), as a .run line `NAME -> Cn yaw mom = 0` does; may be given once per control |
| `--cg` | `<X>` |  | Put the center of gravity at this x (in the .avl file's lengths), as the run case's X_cg does, and trim there; the mass and the inertia stay |
| `--trailing-legs` |  |  | Count the forces on the vortices' trailing legs along the surfaces too (AVL's option T in OPER's O menu, off there as here); a note on stderr says so, since AVL's listings have no line for it |
| `--no-profile-drag` |  |  | Leave out the strips' profile drag, the .avl file's CDCL polars (AVL's option V switched off); the run case's CDo stays |
| `--body-velocity` |  |  | Let the bound legs see the bodies' velocity as well as the vortices' (AVL's option N); without bodies nothing changes |
| `--design` | `<NAME=VAL>` |  | Set a design variable (AVL's DELDES, which the geometry's ADES/DESIGN lines scale) for the solve; may be given once per design variable (they are zero otherwise, as in AVL) |
| `--mrf` | `<FILE>` |  | Also write AVL's machine-readable HM file into this file (with --case all, every case's in order) |
| `--polars` | `<FILE>` |  | Solve (and trim) with each strip's profile drag and section moment from section polar tables instead of the .avl file's CDCL (VOLAR's own), as volar solve --polars reads them |
| `--karman-tsien` |  |  | With --polars: the polar tables were measured at Mach 0; read them with the Karman-Tsien rule at the case's Mach number (each strip's cl taken back to Mach 0, cm corrected; VOLAR's own) |
| `--wave-drag` | `<KAPPA>` |  | Add Lock's wave drag, 20 (M - M_cr)^4 above each strip's Korn critical Mach number, to its profile drag (with --polars); KAPPA is Korn's technology factor, 0.87 conventional, 0.95 supercritical (VOLAR's own); with --json, cdw is its share of CD |
| `--kappa` | `<KAPPA>` |  | With --karman-tsien: the technology factor of the critical Mach checks (the warnings and the JSON's strip lists) without --wave-drag (default 0.87, a conventional section; VOLAR's own) |
| `--json` |  |  | Print the hinge moments of each case as one JSON object instead (see docs/cli-json.md) |
| `-o`, `--output` | `<FILE>` |  | Write the listing (or JSON) to this file instead of stdout; an existing file is refused unless --force |
| `--force` |  |  | Replace existing --output and --mrf files |
| `-q`, `--quiet` |  |  | Leave out the .avl and .run files' warnings on stderr (errors are still printed) |

## `volar modes`

Trim every run case of a configuration as AVL's session does before its MODE menu, and print the eigenvalues of each case's dynamics as AVL's eigenvalue file (eig.txt) holds them

Usage: `volar modes [OPTIONS] <FILE>`

| Argument | Meaning |
|----------|---------|
| `<FILE>` | The .avl file (with the .run file, and the .mass file for the length unit, beside it) |

| Option | Value | Default | Meaning |
|--------|-------|---------|---------|
| `--case` | `<N\|all>` | `all` | The run case to print, from 1, or all (the default), or a list of cases and ranges such as 1,3 or 2-4; every case is still trimmed in order, as the session does |
| `--run` | `<FILE>` |  | Read the run cases from this .run file instead of the one beside the .avl file |
| `--mass` | `<FILE>` |  | Read the mass, inertia, gravity, density and units from this .mass file instead of the one beside the .avl file |
| `--json` |  |  | Print each case's eigenvalues and state as one JSON object instead (see docs/cli-json.md) |
| `--eig` | `<FILE>` |  | Also write AVL's eigenvalue file (what the MODE menu's W command writes; the text output) into this file; with swept --polars its blank second line names them, which AVL still reads |
| `--locus` | `<FILE>` |  | Also write the root-locus points the MODE menu's plot draws after N into this file, as CSV (case, sigma, omega): each case's eigenvalues with omega >= -1e-4, in the listing's order (a VOLAR addition, for plotting elsewhere); with --approximate or --rate-terms a fourth column, system, names whose roots they are |
| `--system` | `<FILE>` |  | Also write each case's state-space matrices A and B into this file, as the MODE menu's S command prints them (its SC command with --approximate), after a "Run case N..." line when there are several cases; with --json each case holds them at full precision too (matrices) |
| `--table` |  |  | Print each case's modes as a table instead: name, eigenvalue, natural frequency, damping ratio, period and time to half or double amplitude (a VOLAR addition); with --polars a footer names the side file and the strips clamped at the trimmed state, and with --karman-tsien also counts those past Korn's critical Mach |
| `--conditions` |  |  | With --table or --json: each mode's eigenvalue condition number (how far the eigenvalue can move per unit change of the system matrix; a VOLAR addition), as a table column or a JSON field |
| `--levels` | `<CAT,CLASS>` |  | With --table or --json: each named mode's MIL-F-8785C level for a flight-phase category and aircraft class (CAT,CLASS such as A,IIL: CAT A, B or C; CLASS I, IIL, IIC, III or IV), and the short period's control anticipation parameter, n/alpha and pair level (a VOLAR addition) |
| `--mass-sensitivities` |  |  | With --json: each mode's eigenvalue change per unit of the mass, the principal inertias and the products of inertia (a VOLAR addition, volar_dyn::eigen::mass_sensitivities), in the mass file's units |
| `--cg-margin` |  |  | With --table or --json: how far aft each case's CG can move, its trim held by a couple, before the number of its unstable modes changes, and which mode turns there, looked for up to one Cref (a VOLAR addition) |
| `--margins` | `<FROM,TO>` |  | With --table or --json: how far each of the 36 force and moment derivatives of a case can be scaled before a mode crosses neutral stability, and which mode, the first crossing on the way from one scale to the other in 40 steps (1,3 as the derivatives grow, 1,0 as they shrink), and the same for the mass, Ixx, Iyy and Izz (a VOLAR addition) |
| `--shapes` |  |  | With --table or --json: each mode's shape, the amplitude and phase of every state over the pitch angle's (short period, phugoid) or the bank angle's (Dutch roll, roll, spiral), with the velocities over the speed, the rates over the mode's frequency and the positions over the speed by that frequency (a VOLAR addition) |
| `--closed-forms` |  |  | With --table or --json: each mode beside its textbook closed form (Etkin and Reid, Dynamics of Flight, sections 6.3 and 6.4), made of a few terms of the case's system, and how far off that is; the phugoid also beside a form that counts the lag of the angle of attack and the pitch rate, the Dutch roll beside one that counts the airplane's roll (a VOLAR addition) |
| `--apparent-about-cg` |  |  | Take the air's apparent inertia about each case's CG, as its own inertia is, instead of about the .avl file's origin as AVL does (a VOLAR addition; on the b737 sample it moves the short period by 6 percent) |
| `--order` | `real, eispack` | `real` | The order of each case's eigenvalues (in the text, --table and --json): real (by real part, then imaginary part from the top; the default) or eispack (EISPACK RG's order, as AVL's MODE menu lists them after N) |
| `--approximate` |  |  | Take each case's dynamics by Etkin's approximate expressions (decoupled longitudinal and lateral equations, principal inertias, no apparent mass), as the MODE menu's C command builds them, instead of the full system of its N command |
| `--rate-terms` |  |  | Add VOLAR's alpha-dot and beta-dot terms (from the lagged wake; not in AVL) to each case's system, as the MODE menu's N and C build it with the O menu's RT switch on; --table then also lists each mode's damping without and with them |
| `--lag` | `x, along` | `x` | How --rate-terms measures the wake lag: x (Etkin's tail lag, the default) or along the freestream at each case's alpha and beta |
| `--lag-pairs` | `<UP:DOWN,...>` |  | With --rate-terms: lag these surfaces behind those, by name (UPSTREAM:DOWNSTREAM, comma-separated, as for volar derivs), whatever their COMPONENTs (lags in x; VOLAR's own) |
| `--polars` | `<FILE>` |  | Trim each run case with section polar tables (as volar trim --polars reads them and trims, from a fresh session) before its system is built, so the polars' drag and moments shape the modes |
| `--karman-tsien` |  |  | With --polars: the polar tables were measured at Mach 0; read them with the Karman-Tsien rule at the case's Mach number (each strip's cl taken back to Mach 0, cm corrected; VOLAR's own) |
| `--wave-drag` | `<KAPPA>` |  | Add Lock's wave drag, 20 (M - M_cr)^4 above each strip's Korn critical Mach number, to its profile drag (with --polars); KAPPA is Korn's technology factor, 0.87 conventional, 0.95 supercritical (VOLAR's own); with --json, cdw is its share of CD |
| `--kappa` | `<KAPPA>` |  | With --karman-tsien: the technology factor of the critical Mach checks (the warnings and the JSON's strip lists) without --wave-drag (default 0.87, a conventional section; VOLAR's own) |
| `--cl` | `<X>` |  | Trim alpha of each case to this lift coefficient (CL) instead of its alpha constraint, as volar trim --cl does, before its system is built |
| `--velocity` | `<V>` |  | Trim each case for level flight at this velocity (in the .mass file's units), as volar trim --velocity does (OPER's C1, then V) |
| `--cm-zero` | `<CONTROL>` |  | Trim this control of each case to zero pitching moment (Cm), as volar trim --cm-zero does; may be repeated |
| `--roll-zero` | `<CONTROL>` |  | Trim this control of each case to zero rolling moment, as volar trim --roll-zero does; may be repeated |
| `--yaw-zero` | `<CONTROL>` |  | Trim this control of each case to zero yawing moment, as volar trim --yaw-zero does; may be repeated |
| `--cg` | `<X>` |  | Put each case's center of gravity at this x, as volar trim --cg does (the run case's X_cg); the mass and the inertia stay |
| `--design` | `<NAME=VAL>` |  | Set a design variable (AVL's DELDES, which the geometry's DESIGN lines scale), as OPER's DE command does before MODE; may be given once per design variable (they are zero otherwise, as in AVL) |
| `--trailing-legs` |  |  | Count the forces on the vortices' trailing legs along the surfaces too (AVL's option T in OPER's O menu, off there as here); a note on stderr says so, since AVL's listings have no line for it |
| `--no-profile-drag` |  |  | Leave out the strips' profile drag, the .avl file's CDCL polars (AVL's option V switched off); the run case's CDo stays |
| `--body-velocity` |  |  | Let the bound legs see the bodies' velocity as well as the vortices' (AVL's option N); without bodies nothing changes |
| `--fresh` |  |  | Trim each run case from a session of its own (a VOLAR addition). Without it the cases share one session, as in AVL, where the bodies' part of the rate derivatives stays about the first case's centre of gravity when a later case moves it. --polars always trims so |
| `--animate` | `<DIR>` |  | Instead, write each mode's animation frames of the one run case asked for (time, position and angles, as CSV for a viewer) into DIR as NAME_mode1.csv, NAME_mode2.csv, ..., the case trimmed from a fresh session as MODE's N does, and list the files with each mode's name (a VOLAR addition) |
| `--dt-frame` | `<SECONDS>` | `0.05` | With --animate: the time between two frames, seconds (the MODE menu's T value DTMOVIE) |
| `--movie-time` | `<SECONDS>` | `10` | With --animate: the length of the animation, seconds (the MODE menu's T value TMOVIE) |
| `-q`, `--quiet` |  |  | Leave out the .avl and .run files' warnings on stderr (errors are still printed) |
| `-o`, `--output` | `<FILE>` |  | Write the output (text or JSON) into this file instead of standard output; an existing file is refused unless --force |
| `--force` |  |  | Replace an existing --output, --eig, --locus or --system file, or --animate's files (AVL's W and S commands ask before they overwrite one) |

## `volar trim`

Trim one run case of a configuration with AVL's Newton loop (EXEC, as OPER's X command does, also for a case that needs no trim) and print its iteration listing and the total forces (FT)

Usage: `volar trim [OPTIONS] <FILE>`

| Argument | Meaning |
|----------|---------|
| `<FILE>` | The .avl file |

| Option | Value | Default | Meaning |
|--------|-------|---------|---------|
| `--case` | `<N\|all>` | `1` | The run case to trim, from 1 (without a .run file, AVL's one default case), or all: every run case in order, skipping (and naming) those whose trim fails; or a list of cases and ranges such as 1,3 or 2-4, run in that order |
| `--run` | `<FILE>` |  | Read the run cases from this .run file instead of the one beside the .avl file |
| `--mass` | `<FILE>` |  | Read the mass, inertia, gravity, density and units from this .mass file instead of the one beside the .avl file |
| `--alpha` | `<DEG>` |  | Set alpha directly to this angle (degrees) |
| `--beta` | `<DEG>` |  | Set beta directly to this angle (degrees) |
| `--mach` | `<M>` |  | Use this Mach number instead of the run case's |
| `--control` | `<NAME=DEG>` |  | Set a control's deflection directly (degrees); may be given once per control |
| `--trailing-legs` |  |  | Count the forces on the vortices' trailing legs along the surfaces too (AVL's option T in OPER's O menu, off there as here); a note on stderr says so, since AVL's listings have no line for it |
| `--no-profile-drag` |  |  | Leave out the strips' profile drag, the .avl file's CDCL polars (AVL's option V switched off); the run case's CDo stays |
| `--body-velocity` |  |  | Let the bound legs see the bodies' velocity as well as the vortices' (AVL's option N); without bodies nothing changes |
| `--design` | `<NAME=VAL>` |  | Set a design variable (AVL's DELDES, which the geometry's ADES/DESIGN lines scale) for the solve; may be given once per design variable (they are zero otherwise, as in AVL) |
| `--max-iterations` | `<N>` |  | The most Newton iterations EXEC may take before it gives up (AVL's 20 by default) |
| `--polars` | `<FILE>` |  | Trim with each strip's profile drag and section moment from section polar tables instead of the .avl file's CDCL (VOLAR's own), as volar solve --polars reads them |
| `--karman-tsien` |  |  | With --polars: the polar tables were measured at Mach 0; read them with the Karman-Tsien rule at the case's Mach number (each strip's cl taken back to Mach 0, cm corrected; VOLAR's own) |
| `--wave-drag` | `<KAPPA>` |  | With --polars: add Lock's wave drag, 20 (M - M_cr)^4 above each strip's Korn critical Mach number (its cl, thickness ratio and quarter-chord sweep), to its profile drag; KAPPA is Korn's technology factor, 0.87 for a conventional section and 0.95 for a supercritical one (VOLAR's own); with --json, cdw is its share of CD |
| `--kappa` | `<KAPPA>` |  | With --karman-tsien or --critical-mach: the technology factor of the critical Mach checks (the warnings, the table and the JSON's strip lists) without --wave-drag (default 0.87, a conventional section; VOLAR's own) |
| `--critical-mach` |  |  | Also print each strip's critical Mach number at the trimmed state, as `volar solve --critical-mach` does (VOLAR's own); with --json, each strip gains "t_c", "sweep" and "mcr" |
| `--decamber` |  |  | Also print which strips stall at each trimmed state, as `volar solve --decamber` does (VOLAR's own; see docs/decambering.md): the trim itself stays the lattice's; with --json, each case's `decambered` |
| `--extend-polars` |  |  | With --decamber: carry every section polar that ends past stall on to 90 degrees, as `volar stall --extend-polars` does, so that a strip past its table's last row has a margin too; the other listings read the tables as they are, a line on stderr says from which angles the polars are made up, and the block's last line how many strips see such an angle; with --json, extended_polars and each decambered's made_up |
| `--static-margin` | `<PERCENT>` |  | Put the center of gravity where the trim has this static margin, in percent of Cref ahead of its neutral point (negative: behind it); each run case gets its own place |
| `--cl` | `<X>` |  | Trim alpha to this lift coefficient (CL) instead of the run case's alpha constraint |
| `--velocity` | `<V>` |  | Trim for level flight at this velocity (in the .mass file's units), as OPER's C1 menu does after V: the CL from the run case's mass, gravity and density, the rates zero (a run case of a .run file) |
| `--load-factor` | `<N>` |  | Trim for a pull-up from level flight with the lift at N times the weight (below 1 a push-over), wings level: the CL is N times that of level flight and the pitch rate (N - 1) g / V, at --velocity or the run case's speed (VOLAR's own; AVL's C2 menu turns at N g / V, a loop without the weight) |
| `--cm-zero` | `<CONTROL>` |  | Trim this control to zero pitching moment (Cm), as a .run line `NAME -> Cm pitchmom = 0` does; may be given once per control |
| `--roll-zero` | `<CONTROL>` |  | Trim this control to zero rolling moment (Cl), as a .run line `NAME -> Cl roll mom = 0` does; may be given once per control |
| `--yaw-zero` | `<CONTROL>` |  | Trim this control to zero yawing moment (Cn), as a .run line `NAME -> Cn yaw mom = 0` does; may be given once per control |
| `--cg` | `<X>` |  | Put the center of gravity at this x (in the .avl file's lengths), as the run case's X_cg does, and trim there; the mass and the inertia stay |
| `--convergence` |  |  | Also print how far each trimmed case's CL and CDind are from their values on an endlessly fine mesh, as `volar solve --convergence` does (VOLAR's own): the mesh with twice the vortices is solved at the trimmed state (the same angles, rates and deflections), not trimmed again; with --json, each case's `convergence`; with --polars, that mesh's strips take the polars too |
| `--trim-convergence` |  |  | Also print how far each case's trimmed alpha, beta, rates and deflections are from those on an endlessly fine mesh, estimated (Richardson) by trimming the case to the same targets on the mesh with twice the vortices along the chord and the span (VOLAR's own); with --json, each case's `trim_convergence`; with --polars, that mesh is trimmed with the polars too |
| `--whole-angles` |  |  | Also trim each case again with its controls (and design variables) turned by their whole angles, where AVL takes each deflection as a straight-line change (VOLAR's own; see docs/trim.md), and print the angles, deflections and totals beside AVL's; with --json, each case's `whole_angle_trim`; with --polars, both trims take the polars, and with --decamber the strips that stall come for both too |
| `--elements` | `<VALUES>` |  | Also print the vortex strengths and loads of each element (AVL's FE listing) after each trimmed case; with --json, each strip gains its vortices' Delta Cp as "dcp" and their places along the chord as "x_c", and with --elements=gamma,force also their circulations over the flight speed as "gamma" and their forces [x, y, z] per unit dynamic pressure in geometry axes as "force". --elements=normalwash prints instead what the flow at each surface behind another one comes from (each other surface, the bodies, the flight speed, the controls), as angles: a tail's downwash; with --json, that flow through each control point. With --json, --elements=pressure gives each strip the pressure coefficients of volar pressures on the lower and the upper side of its panels |
| `--mrf` | `<DIR>` |  | Also write AVL's machine-readable files of each trimmed case (ft-N.txt, st-N.txt, sb-N.txt, sm-N.txt, fn-N.txt and fs-N.txt for run case N) into this folder, made if missing, as `volar solve --mrf` does |
| `--json` |  |  | Print each trimmed case (its state, Newton steps, totals and forces) as one JSON object instead, as `volar solve --json` does (see docs/cli-json.md) |
| `-o`, `--output` | `<FILE>` |  | Write the listing (or JSON) to this file instead of stdout; an existing file is refused unless --force |
| `--force` |  |  | Replace existing --output and --mrf files |
| `-q`, `--quiet` |  |  | Leave out the .avl and .run files' warnings on stderr (errors are still printed) |

## `volar shear`

Run one run case of a configuration and print AVL's shear force and bending moment along the span of each surface (the VM listing)

Usage: `volar shear [OPTIONS] <FILE>`

| Argument | Meaning |
|----------|---------|
| `<FILE>` | The .avl file |

| Option | Value | Default | Meaning |
|--------|-------|---------|---------|
| `--case` | `<N\|all>` | `1` | The run case to run, from 1 (without a .run file, AVL's one default case), or all: every run case in order, skipping (and naming) those whose trim fails; or a list of cases and ranges such as 1,3 or 2-4, run in that order |
| `--run` | `<FILE>` |  | Read the run cases from this .run file instead of the one beside the .avl file |
| `--mass` | `<FILE>` |  | Read the mass, inertia, gravity, density and units from this .mass file instead of the one beside the .avl file |
| `--alpha` | `<DEG>` |  | Set alpha directly to this angle (degrees) |
| `--beta` | `<DEG>` |  | Set beta directly to this angle (degrees) |
| `--mach` | `<M>` |  | Use this Mach number instead of the run case's |
| `--control` | `<NAME=DEG>` |  | Set a control's deflection directly (degrees); may be given once per control |
| `--cl` | `<X>` |  | Trim alpha to this lift coefficient (CL) instead of the run case's alpha constraint |
| `--velocity` | `<V>` |  | Trim for level flight at this velocity (in the .mass file's units), as OPER's C1 menu does after V: the CL from the run case's mass, gravity and density, the rates zero (a run case of a .run file) |
| `--load-factor` | `<N>` |  | Trim for a pull-up from level flight with the lift at N times the weight (below 1 a push-over), wings level: the CL is N times that of level flight and the pitch rate (N - 1) g / V, at --velocity or the run case's speed (VOLAR's own; AVL's C2 menu turns at N g / V, a loop without the weight) |
| `--cm-zero` | `<CONTROL>` |  | Trim this control to zero pitching moment (Cm), as a .run line `NAME -> Cm pitchmom = 0` does; may be given once per control |
| `--roll-zero` | `<CONTROL>` |  | Trim this control to zero rolling moment (Cl), as a .run line `NAME -> Cl roll mom = 0` does; may be given once per control |
| `--yaw-zero` | `<CONTROL>` |  | Trim this control to zero yawing moment (Cn), as a .run line `NAME -> Cn yaw mom = 0` does; may be given once per control |
| `--cg` | `<X>` |  | Put the center of gravity at this x (in the .avl file's lengths), as the run case's X_cg does, and trim there; the mass and the inertia stay |
| `--trailing-legs` |  |  | Count the forces on the vortices' trailing legs along the surfaces too (AVL's option T in OPER's O menu, off there as here); a note on stderr says so, since AVL's listings have no line for it |
| `--no-profile-drag` |  |  | Leave out the strips' profile drag, the .avl file's CDCL polars (AVL's option V switched off); the run case's CDo stays |
| `--body-velocity` |  |  | Let the bound legs see the bodies' velocity as well as the vortices' (AVL's option N); without bodies nothing changes |
| `--design` | `<NAME=VAL>` |  | Set a design variable (AVL's DELDES, which the geometry's ADES/DESIGN lines scale) for the solve; may be given once per design variable (they are zero otherwise, as in AVL) |
| `--mrf` | `<FILE>` |  | Also write AVL's machine-readable VM file into this file (with --case all, every case's in order) |
| `--polars` | `<FILE>` |  | Solve (and trim) with each strip's profile drag and section moment from section polar tables instead of the .avl file's CDCL (VOLAR's own), as volar solve --polars reads them |
| `--karman-tsien` |  |  | With --polars: the polar tables were measured at Mach 0; read them with the Karman-Tsien rule at the case's Mach number (each strip's cl taken back to Mach 0, cm corrected; VOLAR's own) |
| `--wave-drag` | `<KAPPA>` |  | Add Lock's wave drag, 20 (M - M_cr)^4 above each strip's Korn critical Mach number, to its profile drag (with --polars); KAPPA is Korn's technology factor, 0.87 conventional, 0.95 supercritical (VOLAR's own); with --json, cdw is its share of CD |
| `--kappa` | `<KAPPA>` |  | With --karman-tsien: the technology factor of the critical Mach checks (the warnings and the JSON's strip lists) without --wave-drag (default 0.87, a conventional section; VOLAR's own) |
| `--torsion` |  |  | Add each station's torsional moment about the strips' elastic axis to the text or the JSON (VOLAR's own): of what the surface carries outboard, positive nose up on a wing |
| `--at` | `<X/C>` |  | With --torsion: the elastic axis's fraction of the chord behind the leading edge [default: 0.25] |
| `--json` |  |  | Print each case's shear and bending-moment curves as one JSON object instead (see docs/cli-json.md) |
| `-o`, `--output` | `<FILE>` |  | Write the listing (or JSON) to this file instead of stdout; an existing file is refused unless --force |
| `--force` |  |  | Replace existing --output and --mrf files |
| `-q`, `--quiet` |  |  | Leave out the .avl and .run files' warnings on stderr (errors are still printed) |

## `volar run`

Run every run case of a run-case file (.run) on its configuration and print AVL's total forces (FT) of each, as `volar solve --case all --run FILE` does (cases whose trim fails are named on stderr)

Usage: `volar run [OPTIONS] <FILE>`

| Argument | Meaning |
|----------|---------|
| `<FILE>` | The .run file |

| Option | Value | Default | Meaning |
|--------|-------|---------|---------|
| `--avl` | `<AVL>` |  | The configuration [default: NAME.avl for the run-case file NAME.run] |
| `--json` |  |  | Print the run cases' forces as one JSON object instead (as `volar solve --json`; see docs/cli-json.md) |
| `--polars` | `<FILE>` |  | Solve (and trim) each run case with section polar tables, as volar solve --polars reads them |
| `--karman-tsien` |  |  | With --polars: the polar tables were measured at Mach 0; read them with the Karman-Tsien rule at the case's Mach number (each strip's cl taken back to Mach 0, cm corrected; VOLAR's own) |
| `--wave-drag` | `<KAPPA>` |  | Add Lock's wave drag, 20 (M - M_cr)^4 above each strip's Korn critical Mach number, to its profile drag (with --polars); KAPPA is Korn's technology factor, 0.87 conventional, 0.95 supercritical (VOLAR's own); with --json, cdw is its share of CD |
| `--kappa` | `<KAPPA>` |  | With --karman-tsien: the technology factor of the critical Mach checks (the warnings and the JSON's strip lists) without --wave-drag (default 0.87, a conventional section; VOLAR's own) |
| `--trailing-legs` |  |  | Count the forces on the vortices' trailing legs along the surfaces too (AVL's option T in OPER's O menu, off there as here); a note on stderr says so, since AVL's listings have no line for it |
| `--no-profile-drag` |  |  | Leave out the strips' profile drag, the .avl file's CDCL polars (AVL's option V switched off); the run case's CDo stays |
| `--body-velocity` |  |  | Let the bound legs see the bodies' velocity as well as the vortices' (AVL's option N); without bodies nothing changes |
| `--design` | `<NAME=VAL>` |  | Set a design variable (AVL's DELDES, which the geometry's DESIGN lines scale) for every run case; may be given once per design variable (they are zero otherwise, as in AVL) |
| `-o`, `--output` | `<FILE>` |  | Write the output into this file instead of standard output |
| `--force` |  |  | Replace an existing --output file |
| `-q`, `--quiet` |  |  | Leave out the .avl and .run files' warnings on stderr (errors are still printed) |

## `volar loads`

Write the aerodynamic load of every vortex, strip drag polar and body segment of a run case's solved (or trimmed) state as CSV, for a structural model (see docs/loads.md)

Usage: `volar loads [OPTIONS] <FILE>`

| Argument | Meaning |
|----------|---------|
| `<FILE>` | The .avl file (with the .run file beside it) |

| Option | Value | Default | Meaning |
|--------|-------|---------|---------|
| `--case` | `<N\|all>` | `1` | The run case, from 1; or all, or a list of cases and ranges such as 1,3 or 2-4, each written as NAME_caseK.csv (K the case) into the folder --output names (cases whose trim fails are named on stderr) |
| `--run` | `<FILE>` |  | Read the run cases from this .run file instead of the one beside the .avl file |
| `--mass` | `<FILE>` |  | Read the mass, inertia, gravity, density and units from this .mass file instead of the one beside the .avl file |
| `--alpha` | `<DEG>` |  | Set alpha directly to this angle (degrees) |
| `--beta` | `<DEG>` |  | Set beta directly to this angle (degrees) |
| `--mach` | `<M>` |  | Use this Mach number instead of the run case's |
| `--control` | `<NAME=DEG>` |  | Set a control's deflection directly (degrees); may be given once per control |
| `--cl` | `<X>` |  | Trim alpha to this lift coefficient (CL) instead of the run case's alpha constraint |
| `--velocity` | `<V>` |  | Trim for level flight at this velocity (in the .mass file's units), as OPER's C1 menu does after V: the CL from the run case's mass, gravity and density, the rates zero (a run case of a .run file) |
| `--load-factor` | `<N>` |  | Trim for a pull-up from level flight with the lift at N times the weight (below 1 a push-over), wings level: the CL is N times that of level flight and the pitch rate (N - 1) g / V, at --velocity or the run case's speed (VOLAR's own; AVL's C2 menu turns at N g / V, a loop without the weight) |
| `--cm-zero` | `<CONTROL>` |  | Trim this control to zero pitching moment (Cm), as a .run line `NAME -> Cm pitchmom = 0` does; may be given once per control |
| `--roll-zero` | `<CONTROL>` |  | Trim this control to zero rolling moment (Cl), as a .run line `NAME -> Cl roll mom = 0` does; may be given once per control |
| `--yaw-zero` | `<CONTROL>` |  | Trim this control to zero yawing moment (Cn), as a .run line `NAME -> Cn yaw mom = 0` does; may be given once per control |
| `--cg` | `<X>` |  | Put the center of gravity at this x (in the .avl file's lengths), as the run case's X_cg does, and trim there; the mass and the inertia stay |
| `--q` | `<PA>` | `1` | The dynamic pressure that multiplies each force: 1 gives the forces per unit dynamic pressure; in pascals with the geometry in metres the forces are in newtons |
| `--polars` | `<FILE>` |  | Solve (and trim) with section polar tables (as volar solve --polars reads them): the viscous loads then hold each strip's polar drag |
| `--karman-tsien` |  |  | With --polars: the polar tables were measured at Mach 0; read them with the Karman-Tsien rule at the case's Mach number (each strip's cl taken back to Mach 0, cm corrected; VOLAR's own) |
| `--wave-drag` | `<KAPPA>` |  | Add Lock's wave drag, 20 (M - M_cr)^4 above each strip's Korn critical Mach number, to its profile drag (with --polars); KAPPA is Korn's technology factor, 0.87 conventional, 0.95 supercritical (VOLAR's own); with --json, cdw is its share of CD |
| `--kappa` | `<KAPPA>` |  | With --karman-tsien: the technology factor of the critical Mach checks (the warnings and the JSON's strip lists) without --wave-drag (default 0.87, a conventional section; VOLAR's own) |
| `--trailing-legs` |  |  | Count the forces on the vortices' trailing legs along the surfaces too (AVL's option T in OPER's O menu, off there as here); a note on stderr says so, since AVL's listings have no line for it |
| `--no-profile-drag` |  |  | Leave out the strips' profile drag, the .avl file's CDCL polars (AVL's option V switched off); the run case's CDo stays |
| `--body-velocity` |  |  | Let the bound legs see the bodies' velocity as well as the vortices' (AVL's option N); without bodies nothing changes |
| `--design` | `<NAME=VAL>` |  | Set a design variable (AVL's DELDES, which the geometry's DESIGN lines scale); may be given once per design variable (they are zero otherwise, as in AVL) |
| `--json` |  |  | Print the loads as one JSON object instead of the CSV (see docs/cli-json.md); with several run cases, NAME_caseK.json files |
| `--resultant` |  |  | Also print on stderr the summed force of each kind of load (surface, viscous, body; with --polars the section couples too) and in all, with its moment about the run case's reference point, then the total as coefficients (`CX CY CZ Cl Cm Cn`, AVL's body axes, with the run case's `CDo`) |
| `--couples` |  |  | With --polars, also write one couple line per strip: its section pitching moment (at the quarter-chord point, the moment vector in the force columns; see docs/loads.md) |
| `--per-strip` |  |  | Sum the loads strip by strip, for a beam model: one row per strip with its force and its moment about the strip's quarter-chord point (with --couples its section moment too), then the body loads |
| `--at` | `<X/C>` |  | With --per-strip: take the moments about this fraction of each strip's chord behind its leading edge, such as a beam model's elastic axis [default: 0.25] |
| `-o`, `--output` | `<FILE\|DIR>` |  | Write the CSV into this file instead of standard output; with several run cases, the folder for their files (made if missing) |
| `--force` |  |  | Replace an existing --output file (or case files in the folder) |
| `-q`, `--quiet` |  |  | Leave out the .avl and .run files' warnings on stderr (errors are still printed) |

## `volar survey`

Print the flow's velocity at points off the configuration for a run case's solved (or trimmed) state, as AVL's OB menu lists its off-body flow survey: the velocity over the freestream speed, its size, the Mach number, the flow angles and the pressure coefficient

Usage: `volar survey [OPTIONS] <--points <FILE>|--line <X,Y,Z:X,Y,Z:COUNT>|--grid <P1:P2:P3:P4:N:M>> <FILE>`

| Argument | Meaning |
|----------|---------|
| `<FILE>` | The .avl file (with the .run file beside it) |

| Option | Value | Default | Meaning |
|--------|-------|---------|---------|
| `--case` | `<N\|all>` | `1` | The run case, from 1; or all, or a list of cases and ranges such as 1,3 or 2-4, each written as NAME_caseK.EXT (K the case) into the folder --output names (cases whose trim fails are named on stderr) |
| `--points` | `<FILE>` |  | Read the points from this file: x y z on each line, apart by blanks or commas (`!` and `#` start a comment), or - to read them from standard input; may be given more than once |
| `--line` | `<X,Y,Z:X,Y,Z:COUNT>` |  | COUNT points evenly from one point to another; may be given more than once |
| `--grid` | `<P1:P2:P3:P4:N:M>` |  | A patch of points with these four corners, in order around it: N from corner 1 to 2 by M from corner 2 to 3; may be given more than once |
| `--run` | `<FILE>` |  | Read the run cases from this .run file instead of the one beside the .avl file |
| `--mass` | `<FILE>` |  | Read the mass, inertia, gravity, density and units from this .mass file instead of the one beside the .avl file |
| `--alpha` | `<DEG>` |  | Set alpha directly to this angle (degrees) |
| `--beta` | `<DEG>` |  | Set beta directly to this angle (degrees) |
| `--mach` | `<M>` |  | Use this Mach number instead of the run case's |
| `--control` | `<NAME=DEG>` |  | Set a control's deflection directly (degrees); may be given once per control |
| `--state-from` | `<FILE>` |  | Run at the state that `volar trim --json` or `volar solve --json` wrote to this file for the --case: its alpha, beta, nonzero rates p'b/2V, qc/2V, r'b/2V and every control deflection; - reads it from standard input |
| `--cl` | `<X>` |  | Trim alpha to this lift coefficient (CL) instead of the run case's alpha constraint |
| `--velocity` | `<V>` |  | Trim for level flight at this velocity (in the .mass file's units), as OPER's C1 menu does after V: the CL from the run case's mass, gravity and density, the rates zero (a run case of a .run file) |
| `--load-factor` | `<N>` |  | Trim for a pull-up from level flight with the lift at N times the weight (below 1 a push-over), wings level: the CL is N times that of level flight and the pitch rate (N - 1) g / V, at --velocity or the run case's speed (VOLAR's own; AVL's C2 menu turns at N g / V, a loop without the weight) |
| `--cm-zero` | `<CONTROL>` |  | Trim this control to zero pitching moment (Cm), as a .run line `NAME -> Cm pitchmom = 0` does; may be given once per control |
| `--roll-zero` | `<CONTROL>` |  | Trim this control to zero rolling moment (Cl), as a .run line `NAME -> Cl roll mom = 0` does; may be given once per control |
| `--yaw-zero` | `<CONTROL>` |  | Trim this control to zero yawing moment (Cn), as a .run line `NAME -> Cn yaw mom = 0` does; may be given once per control |
| `--cg` | `<X>` |  | Put the center of gravity at this x (in the .avl file's lengths), as the run case's X_cg does, and trim there; the mass and the inertia stay |
| `--trailing-legs` |  |  | Count the forces on the vortices' trailing legs along the surfaces too (AVL's option T in OPER's O menu, off there as here); a note on stderr says so, since AVL's listings have no line for it |
| `--no-profile-drag` |  |  | Leave out the strips' profile drag, the .avl file's CDCL polars (AVL's option V switched off); the run case's CDo stays |
| `--body-velocity` |  |  | Let the bound legs see the bodies' velocity as well as the vortices' (AVL's option N); without bodies nothing changes |
| `--design` | `<NAME=VAL>` |  | Set a design variable (AVL's DELDES, which the geometry's DESIGN lines scale); may be given once per design variable (they are zero otherwise, as in AVL) |
| `--csv` |  |  | Print the points as CSV with every digit instead of AVL's listing |
| `--json` |  |  | Print the state, the reference values and the points as one JSON object instead (see docs/cli-json.md) |
| `--vtk` |  |  | Print a VTK file for ParaView instead: the points of each --line joined, those of each --grid as a surface, with the velocity, the Mach number, the flow angles and cp0 |
| `-o`, `--output` | `<FILE>` |  | Write the listing (CSV, JSON or VTK) to this file instead of stdout; an existing file is refused unless --force |
| `--force` |  |  | Replace an existing --output file |
| `-q`, `--quiet` |  |  | Leave out the .avl and .run files' warnings on stderr (errors are still printed) |

## `volar pressures`

Print the pressure coefficients on the wing's real upper and lower surfaces for a run case's solved (or trimmed) state, as AVL's CPOM finds them: each vortex element's load, half on either side, and the pressure from the airfoil's thickness

Usage: `volar pressures [OPTIONS] <FILE>`

| Argument | Meaning |
|----------|---------|
| `<FILE>` | The .avl file (with the .run file beside it) |

| Option | Value | Default | Meaning |
|--------|-------|---------|---------|
| `--case` | `<N\|all>` | `1` | The run case, from 1; or all, or a list of cases and ranges such as 1,3 or 2-4, each written as NAME_caseK.EXT (K the case) into the folder --output names (cases whose trim fails are named on stderr) |
| `--run` | `<FILE>` |  | Read the run cases from this .run file instead of the one beside the .avl file |
| `--mass` | `<FILE>` |  | Read the mass, inertia, gravity, density and units from this .mass file instead of the one beside the .avl file |
| `--alpha` | `<DEG>` |  | Set alpha directly to this angle (degrees) |
| `--beta` | `<DEG>` |  | Set beta directly to this angle (degrees) |
| `--mach` | `<M>` |  | Use this Mach number instead of the run case's |
| `--control` | `<NAME=DEG>` |  | Set a control's deflection directly (degrees); may be given once per control |
| `--cl` | `<X>` |  | Trim alpha to this lift coefficient (CL) instead of the run case's alpha constraint |
| `--velocity` | `<V>` |  | Trim for level flight at this velocity (in the .mass file's units), as OPER's C1 menu does after V: the CL from the run case's mass, gravity and density, the rates zero (a run case of a .run file) |
| `--load-factor` | `<N>` |  | Trim for a pull-up from level flight with the lift at N times the weight (below 1 a push-over), wings level: the CL is N times that of level flight and the pitch rate (N - 1) g / V, at --velocity or the run case's speed (VOLAR's own; AVL's C2 menu turns at N g / V, a loop without the weight) |
| `--cm-zero` | `<CONTROL>` |  | Trim this control to zero pitching moment (Cm), as a .run line `NAME -> Cm pitchmom = 0` does; may be given once per control |
| `--roll-zero` | `<CONTROL>` |  | Trim this control to zero rolling moment (Cl), as a .run line `NAME -> Cl roll mom = 0` does; may be given once per control |
| `--yaw-zero` | `<CONTROL>` |  | Trim this control to zero yawing moment (Cn), as a .run line `NAME -> Cn yaw mom = 0` does; may be given once per control |
| `--cg` | `<X>` |  | Put the center of gravity at this x (in the .avl file's lengths), as the run case's X_cg does, and trim there; the mass and the inertia stay |
| `--trailing-legs` |  |  | Count the forces on the vortices' trailing legs along the surfaces too (AVL's option T in OPER's O menu, off there as here); a note on stderr says so, since AVL's listings have no line for it |
| `--no-profile-drag` |  |  | Leave out the strips' profile drag, the .avl file's CDCL polars (AVL's option V switched off); the run case's CDo stays |
| `--body-velocity` |  |  | Let the bound legs see the bodies' velocity as well as the vortices' (AVL's option N); without bodies nothing changes |
| `--design` | `<NAME=VAL>` |  | Set a design variable (AVL's DELDES, which the geometry's DESIGN lines scale); may be given once per design variable (they are zero otherwise, as in AVL) |
| `--format` | `csv, avl, vtk` | `csv` | What to print: one CSV row per vortex element, AVL's cpoml.dat (the surfaces' grids, then the elements' centres and pressures, the lower and upper pressures swapped as AVL 3.52 has them), or a VTK file of the two surfaces for ParaView |
| `--json` |  |  | Print the state, the reference values and the elements' pressures as one JSON object instead (see docs/cli-json.md) |
| `-o`, `--output` | `<FILE>` |  | Write the pressures to this file instead of stdout; an existing file is refused unless --force |
| `--force` |  |  | Replace an existing --output file |
| `-q`, `--quiet` |  |  | Leave out the .avl and .run files' warnings on stderr (errors are still printed) |

## `volar grid`

Solve a full-factorial grid of states about a run case's state (a VOLAR addition): every combination of the --vary values, as a CSV table of the inputs (angles in radians), forces, moments and Trefftz-plane values

Usage: `volar grid [OPTIONS] <FILE>`

| Argument | Meaning |
|----------|---------|
| `<FILE>` | The .avl file (with the .run file beside it) |

| Option | Value | Default | Meaning |
|--------|-------|---------|---------|
| `--case` | `<N>` | `1` | The run case whose state (trimmed when the case needs it) the grid varies, from 1 |
| `--run` | `<FILE>` |  | Read the run cases from this .run file instead of the one beside the .avl file |
| `--mass` | `<FILE>` |  | Read the mass, inertia, gravity, density and units from this .mass file instead of the one beside the .avl file |
| `--design` | `<NAME=VAL>` |  | Set a design variable (AVL's DELDES) for the case's state and every state of the grid; may be given once per design variable (they are zero otherwise, as in AVL) |
| `--cl` | `<X>` |  | Trim alpha to this lift coefficient (CL) instead of the run case's alpha constraint |
| `--velocity` | `<V>` |  | Trim for level flight at this velocity (in the .mass file's units), as OPER's C1 menu does after V: the CL from the run case's mass, gravity and density, the rates zero (a run case of a .run file) |
| `--load-factor` | `<N>` |  | Trim for a pull-up from level flight with the lift at N times the weight (below 1 a push-over), wings level: the CL is N times that of level flight and the pitch rate (N - 1) g / V, at --velocity or the run case's speed (VOLAR's own; AVL's C2 menu turns at N g / V, a loop without the weight) |
| `--cm-zero` | `<CONTROL>` |  | Trim this control to zero pitching moment (Cm), as a .run line `NAME -> Cm pitchmom = 0` does; may be given once per control |
| `--roll-zero` | `<CONTROL>` |  | Trim this control to zero rolling moment (Cl), as a .run line `NAME -> Cl roll mom = 0` does; may be given once per control |
| `--yaw-zero` | `<CONTROL>` |  | Trim this control to zero yawing moment (Cn), as a .run line `NAME -> Cn yaw mom = 0` does; may be given once per control |
| `--cg` | `<X>` |  | Put the center of gravity at this x (in the .avl file's lengths), as the run case's X_cg does, and trim there; the mass and the inertia stay |
| `--vary` | `<VAR=FROM:TO:COUNT>` |  | A variable and its values: alpha or beta (degrees), wx, wy or wz (the rotation rate in geometry axes, per unit speed and length), mach, xref, a control's name (degrees) or a design variable's (its own unit; the run case is trimmed once, with --design's values, and the table has a column gK for the file's K-th); give one --vary per variable, the first changing slowest |
| `--states` | `<TABLE.csv>` |  | Instead of --vary, solve the states a table written by volar grid lists (their alpha, beta, rotation rate and deflections, their Mach numbers if the table has a mach column and their design variables if it has a gK column; else the Mach number is the run case's, as is the reference point) |
| `--fast` |  |  | Solve the states in batches with a shared setup (equal to round-off) instead of each alone; not with --polars, whose states each get their own exact solve |
| `--polars` | `<FILE>` |  | Solve each state with the section polars this side file names (its lines and polar CSVs, as volar solve --polars reads them): their drag and moments at each strip's Reynolds number; with --json each row also holds clamped, critical_mach_strips, near_critical_strips and, with --wave-drag, cdw |
| `--karman-tsien` |  |  | With --polars: the polar tables were measured at Mach 0; read them with the Karman-Tsien rule at the case's Mach number (each strip's cl taken back to Mach 0, cm corrected; VOLAR's own) |
| `--wave-drag` | `<KAPPA>` |  | Add Lock's wave drag, 20 (M - M_cr)^4 above each strip's Korn critical Mach number, to its profile drag (with --polars); KAPPA is Korn's technology factor, 0.87 conventional, 0.95 supercritical (VOLAR's own); with --json, cdw is its share of CD |
| `--kappa` | `<KAPPA>` |  | With --karman-tsien or --critical-mach: the technology factor of the critical Mach checks (the warnings, the table and the JSON's strip lists) without --wave-drag (default 0.87, a conventional section; VOLAR's own) |
| `--critical-mach` |  |  | Add a column past_mcr: how many strips are past their critical Mach number at each state, from Korn's equation (each strip's cl, thickness ratio and quarter-chord sweep, a conventional section or --kappa's or --wave-drag's factor; VOLAR's own); with --json each row names them in critical_mach_strips and those within 0.05 below in near_critical_strips |
| `--trailing-legs` |  |  | Count the forces on the vortices' trailing legs along the surfaces too (AVL's option T in OPER's O menu, off there as here); a note on stderr says so, since AVL's listings have no line for it |
| `--no-profile-drag` |  |  | Leave out the strips' profile drag, the .avl file's CDCL polars (AVL's option V switched off); the run case's CDo stays |
| `--body-velocity` |  |  | Let the bound legs see the bodies' velocity as well as the vortices' (AVL's option N); without bodies nothing changes |
| `--derivatives` |  |  | Add the stability derivatives CLa, CYb, Clp, Cmq, Cnr and Cma |
| `--printed-moments` |  |  | Add the roll and yaw moments with the signs AVL prints: Cl_std and Cn_std in body axes (Cltot, Cntot), Cl_stab and Cn_stab in stability axes (Cl'tot, Cn'tot); the table's Cl and Cn have the opposite sign |
| `--json` |  |  | Print the table as one JSON object instead (see docs/cli-json.md) |
| `--progress` |  |  | Print the points solved so far on stderr as the grid runs |
| `--timing` |  |  | Print on stderr how many states and factorized setups the grid took, and how long each stage took |
| `-o`, `--output` | `<FILE>` |  | Write the table into this file instead of standard output |
| `--parquet` | `<FILE>` |  | Also write the table as a Parquet file (one column per CSV column, null outputs in failed rows, an error column) |
| `--force` |  |  | Replace an existing --output or --parquet file |
| `-q`, `--quiet` |  |  | Leave out the .avl and .run files' warnings on stderr (errors are still printed) |

## `volar response`

Print the time history of a run case's linear dynamics (the state-space system `volar modes` uses, about the case trimmed as AVL's session does) after a control step or doublet, or a step gust, from rest, as CSV: the time, then the twelve states

With --json the series are the CSV's numbers bit for bit, and with --degrees the angle and rate columns carry _deg in columns too

Usage: `volar response [OPTIONS] --step <SIZE> <--control <NAME>|--gust <AXIS>> <FILE>`

| Argument | Meaning |
|----------|---------|
| `<FILE>` | The .avl file (with the .run file, and the .mass file for the length unit and the mass, beside it) |

| Option | Value | Default | Meaning |
|--------|-------|---------|---------|
| `--case` | `<N>` | `1` | The run case, from 1; every case before it is still trimmed in order, as the session does |
| `--run` | `<FILE>` |  | Read the run cases from this .run file instead of the one beside the .avl file |
| `--mass` | `<FILE>` |  | Read the mass, inertia, gravity, density and units from this .mass file instead of the one beside the .avl file |
| `--control` | `<NAME>` |  | Deflect this control (its name in the .avl file) |
| `--gust` | `u, v, w` |  | Instead, a step gust along this body axis |
| `--step` | `<SIZE>` |  | The control's deflection (its units, degrees for AVL's controls) or the gust's air velocity (the run case's speed units) |
| `--doublet` | `<HALF>` |  | Make the control input a doublet: the step for HALF seconds, its negative for HALF seconds, then zero |
| `--damper` | `<CONTROL:STATE=GAIN>` |  | Put a damper to work, the loop of volar bode --loop: besides the input, CONTROL (its name in the .avl file) moves by minus GAIN times this state (u, w, q, theta, v, p, r, phi, x, y, z or psi; an angle or rate in degrees with --degrees, else in radians), such as rudder:r=-20. A gain of zero is the airplane alone. The damper feels how the airplane moves, not how the air of --gust does. A last column, damper, is how far it has turned its control, in the control's units; the step of --control comes on top |
| `--washout` | `<T>` |  | With --damper: a washout filter in its loop, T s / (T s + 1) with this time constant T in seconds, as for volar locus: the damper lets a lasting state through |
| `--servo` | `<S>` |  | With --damper: the control follows it with the lag of a servo, 1 / (S s + 1) with this time constant S in seconds; the input of --control has none |
| `--time` | `<END>` | `10` | The last time, seconds |
| `--dt` | `<DT>` | `0.1` | The time step, seconds |
| `--degrees` |  |  | Write the angles (theta, phi, psi) and rates (p, q, r) in degrees and degrees per second instead of radians |
| `--approximate` |  |  | Use the dynamics by Etkin's approximate expressions (decoupled longitudinal and lateral equations, principal inertias, no apparent mass), as the MODE menu's C command builds them |
| `--rate-terms` |  |  | Add VOLAR's alpha-dot and beta-dot terms (from the lagged wake; not in AVL) to the system, as the MODE menu's N and C build it with the O menu's RT switch on |
| `--lag` | `x, along` | `x` | How --rate-terms measures the wake lag: x (Etkin's tail lag, the default) or along the freestream at the case's alpha and beta |
| `--lag-pairs` | `<UP:DOWN,...>` |  | With --rate-terms: lag these surfaces behind those, by name (UPSTREAM:DOWNSTREAM, comma-separated, as for volar derivs), whatever their COMPONENTs (lags in x; VOLAR's own) |
| `--polars` | `<FILE>` |  | Trim the run case with section polar tables (as volar trim --polars reads them and trims, from a fresh session) before its system is built, as volar modes --polars does |
| `--karman-tsien` |  |  | With --polars: the polar tables were measured at Mach 0; read them with the Karman-Tsien rule at the case's Mach number (each strip's cl taken back to Mach 0, cm corrected; VOLAR's own) |
| `--wave-drag` | `<KAPPA>` |  | Add Lock's wave drag, 20 (M - M_cr)^4 above each strip's Korn critical Mach number, to its profile drag (with --polars); KAPPA is Korn's technology factor, 0.87 conventional, 0.95 supercritical (VOLAR's own); with --json, cdw is its share of CD |
| `--kappa` | `<KAPPA>` |  | With --karman-tsien: the technology factor of the critical Mach checks (the warnings and the JSON's strip lists) without --wave-drag (default 0.87, a conventional section; VOLAR's own) |
| `--design` | `<NAME=VAL>` |  | Set a design variable (AVL's DELDES, which the geometry's DESIGN lines scale), as volar modes --design does; may be given once per design variable (they are zero otherwise, as in AVL) |
| `--trailing-legs` |  |  | Count the forces on the vortices' trailing legs along the surfaces too (AVL's option T in OPER's O menu, off there as here); a note on stderr says so, since AVL's listings have no line for it |
| `--no-profile-drag` |  |  | Leave out the strips' profile drag, the .avl file's CDCL polars (AVL's option V switched off); the run case's CDo stays |
| `--body-velocity` |  |  | Let the bound legs see the bodies' velocity as well as the vortices' (AVL's option N); without bodies nothing changes |
| `--json` |  |  | Print one JSON object instead of the CSV: the file, run file and case, the CSV's column names in order (columns) and each column's values (series), and with --polars the side file and the strips clamped at the trimmed state (clamped) |
| `-q`, `--quiet` |  |  | Leave out the .avl and .run files' warnings on stderr (errors are still printed) |
| `-o`, `--output` | `<FILE>` |  | Write the output (text or JSON) into this file instead of standard output; an existing file is refused unless --force |
| `--force` |  |  | Replace an existing --output file |

## `volar bode`

Print how a run case's linear dynamics (the state-space system `volar modes` uses, about the case trimmed as AVL's session does) answer a sine of a control or of the air, as CSV: the frequency (rad/s), then the gain and the phase (degrees) of each of the twelve states (a VOLAR addition)

A gain is the state's change per unit of the input (per degree for AVL's controls, or per unit of the air's velocity); a phase runs on past 180 degrees rather than jumping back, and is empty for a state that only rounding moves. With --json the series are the CSV's numbers bit for bit

Usage: `volar bode [OPTIONS] <--control <NAME>|--gust <AXIS>> <FILE>`

| Argument | Meaning |
|----------|---------|
| `<FILE>` | The .avl file (with the .run file, and the .mass file for the length unit and the mass, beside it) |

| Option | Value | Default | Meaning |
|--------|-------|---------|---------|
| `--case` | `<N>` | `1` | The run case, from 1; every case before it is still trimmed in order, as the session does |
| `--run` | `<FILE>` |  | Read the run cases from this .run file instead of the one beside the .avl file |
| `--mass` | `<FILE>` |  | Read the mass, inertia, gravity, density and units from this .mass file instead of the one beside the .avl file |
| `--control` | `<NAME>` |  | Move this control in a sine (its name in the .avl file) |
| `--gust` | `u, v, w` |  | Instead, a sine of the air's velocity along this body axis |
| `--frequency` | `<LIST>` | `0.01:100:41` | The frequencies, rad/s: numbers above zero and ranges FROM:TO:COUNT, evenly spaced in log, comma-separated |
| `--db` |  |  | Write the gains in decibels, 20 log10 of each (-inf for a state that does not move) |
| `--summary` |  |  | Write a row per state instead of one per frequency: its gain at the slowest frequency, its largest gain and where that is, and the bandwidth, the lowest frequency where the gain is 3 dB below the slowest one's (empty where it does not fall that far). They are found between the frequencies, not only on them, and are left empty for a state that only rounding moves (a gain below 1e-8 of what a gust gives it) |
| `--loop` | `<STATE=GAIN>` |  | Write the margins of a damper's loop instead: the control moves by minus GAIN times this state (u, w, q, theta, v, p, r, phi, x, y, z or psi; an angle or rate in degrees with --degrees, else in radians). A row per frequency where the loop's phase passes -180 degrees, with what the gain has to be multiplied by for an oscillation that neither grows nor decays (gain_factor, or gain_db with --db), then one per frequency where its gain passes one, with the phase above -180 degrees there (phase, degrees). They are found between the frequencies, not only on them. A last row, closed_loop, is the least damped mode of the airplane with the loop closed at this gain, among those that the loop moves: its frequency (0 for a mode that does not oscillate) and its real part in 1/s, below zero when the loop is stable |
| `--washout` | `<T>` |  | With --loop: a washout filter in the loop, T s / (T s + 1) with this time constant T in seconds, as for volar locus: the damper lets a lasting state through. The filter's own mode is one of those that the loop moves |
| `--servo` | `<S>` |  | With --loop: the control follows the damper with the lag of a servo, 1 / (S s + 1) with this time constant S in seconds, whose own mode is one of those that the loop moves |
| `--degrees` |  |  | Take the angles (theta, phi, psi) and rates (p, q, r) in degrees and degrees per second instead of radians |
| `--approximate` |  |  | Use the dynamics by Etkin's approximate expressions (decoupled longitudinal and lateral equations, principal inertias, no apparent mass), as the MODE menu's C command builds them |
| `--rate-terms` |  |  | Add VOLAR's alpha-dot and beta-dot terms (from the lagged wake; not in AVL) to the system, as the MODE menu's N and C build it with the O menu's RT switch on |
| `--lag` | `x, along` | `x` | How --rate-terms measures the wake lag: x (Etkin's tail lag, the default) or along the freestream at the case's alpha and beta |
| `--lag-pairs` | `<UP:DOWN,...>` |  | With --rate-terms: lag these surfaces behind those, by name (UPSTREAM:DOWNSTREAM, comma-separated, as for volar derivs), whatever their COMPONENTs (lags in x; VOLAR's own) |
| `--polars` | `<FILE>` |  | Trim the run case with section polar tables (as volar trim --polars reads them and trims, from a fresh session) before its system is built, as volar modes --polars does |
| `--karman-tsien` |  |  | With --polars: the polar tables were measured at Mach 0; read them with the Karman-Tsien rule at the case's Mach number (each strip's cl taken back to Mach 0, cm corrected; VOLAR's own) |
| `--wave-drag` | `<KAPPA>` |  | Add Lock's wave drag, 20 (M - M_cr)^4 above each strip's Korn critical Mach number, to its profile drag (with --polars); KAPPA is Korn's technology factor, 0.87 conventional, 0.95 supercritical (VOLAR's own); with --json, cdw is its share of CD |
| `--kappa` | `<KAPPA>` |  | With --karman-tsien: the technology factor of the critical Mach checks (the warnings and the JSON's strip lists) without --wave-drag (default 0.87, a conventional section; VOLAR's own) |
| `--design` | `<NAME=VAL>` |  | Set a design variable (AVL's DELDES, which the geometry's DESIGN lines scale), as volar modes --design does; may be given once per design variable (they are zero otherwise, as in AVL) |
| `--trailing-legs` |  |  | Count the forces on the vortices' trailing legs along the surfaces too (AVL's option T in OPER's O menu, off there as here); a note on stderr says so, since AVL's listings have no line for it |
| `--no-profile-drag` |  |  | Leave out the strips' profile drag, the .avl file's CDCL polars (AVL's option V switched off); the run case's CDo stays |
| `--body-velocity` |  |  | Let the bound legs see the bodies' velocity as well as the vortices' (AVL's option N); without bodies nothing changes |
| `--json` |  |  | Print one JSON object instead of the CSV: the file, run file and case, the CSV's column names in order (columns) and each column's values (series; with --summary the range of the frequencies and a row per state instead), and with --polars the side file and the strips clamped at the trimmed state (clamped) |
| `-q`, `--quiet` |  |  | Leave out the .avl and .run files' warnings on stderr (errors are still printed) |
| `-o`, `--output` | `<FILE>` |  | Write the output (text or JSON) into this file instead of standard output; an existing file is refused unless --force |
| `--force` |  |  | Replace an existing --output file |

## `volar locus`

Print the root locus of a run case (a VOLAR addition): the eigenvalues of its dynamics (as `volar modes` builds them) over a sweep of the flight speed, the mass, the center of gravity or a damper's gain, each mode followed from row to row, one column pair (real, imaginary) per mode

A row prints - for a mode with no eigenvalue in it (next to zero, where AVL's MODE leaves it out); --json writes null there. Where a complex pair splits, its two columns go on with the two real modes, the larger where the imaginary part was positive

Usage: `volar locus [OPTIONS] <--speed <FROM:TO:COUNT>|--mass <FROM:TO:COUNT>|--cg <FROM:TO:COUNT>|--loop <STATE=FROM:TO:COUNT>> <FILE>`

| Argument | Meaning |
|----------|---------|
| `<FILE>` | The .avl file (with the .run file, and the .mass file for the length unit and the mass, beside it) |

| Option | Value | Default | Meaning |
|--------|-------|---------|---------|
| `--case` | `<N>` | `1` | The run case, from 1; every case before it is still trimmed in order, as the session does |
| `--run` | `<FILE>` |  | Read the run cases from this .run file instead of the one beside the .avl file |
| `--mass-file` | `<FILE>` |  | Read the mass, inertia, gravity, density and units from this .mass file instead of the one beside the .avl file (--mass is the sweep of the mass here) |
| `--speed` | `<FROM:TO:COUNT>` |  | Sweep the flight speed (the run case's velocity units) at the case's density, or in level flight with --level; the trimmed state stays, so that without --level the lift is the weight at the case's own speed only (docs/dynamics.md says which limit to believe) |
| `--level` |  |  | Sweep the speed in level flight: each row's density makes lift equal weight at the run case's trimmed CL |
| `--mass` | `<FROM:TO:COUNT>` |  | Instead, sweep the mass (the .mass file's units), scaling the inertias with it (the radii of gyration kept) |
| `--cg` | `<FROM:TO:COUNT>` |  | Instead, sweep the place of the center of gravity along x (the run case's X_cg, in the .avl file's lengths): each row is the case trimmed again there, as volar modes gives it for a .run file with that X_cg; the mass and the inertia stay |
| `--control` | `<NAME>` |  | With --loop: the control that the damper moves (its name in the .avl file) |
| `--loop` | `<STATE=FROM:TO:COUNT>` |  | Instead, sweep the gain of a damper, the loop of volar bode --loop: --control moves by minus the gain times this state (u, w, q, theta, v, p, r, phi, x, y, z or psi; an angle or rate in degrees with --degrees, else in radians), such as q=-1:0:11 |
| `--degrees` |  |  | With --loop: take the angles (theta, phi, psi) and rates (p, q, r) in degrees and degrees per second instead of radians |
| `--washout` | `<T>` |  | With --loop: a washout filter in the loop, T s / (T s + 1) with this time constant T in seconds: the damper lets a lasting state through, such as the yaw rate of a steady turn, and acts on its changes only. The filter has a mode of its own in the table |
| `--servo` | `<S>` |  | With --loop: the control follows the damper with the lag of a servo, 1 / (S s + 1) with this time constant S in seconds. The servo has a mode of its own in the table |
| `--approximate` |  |  | Use the dynamics by Etkin's approximate expressions (decoupled longitudinal and lateral equations, principal inertias, no apparent mass), as the MODE menu's C command builds them |
| `--rate-terms` |  |  | Add VOLAR's alpha-dot and beta-dot terms (from the lagged wake; not in AVL, those of the run case's trimmed state) to each row's system |
| `--lag` | `x, along` | `x` | How --rate-terms measures the wake lag: x (Etkin's tail lag, the default) or along the freestream at the case's alpha and beta |
| `--lag-pairs` | `<UP:DOWN,...>` |  | With --rate-terms: lag these surfaces behind those, by name (UPSTREAM:DOWNSTREAM, comma-separated, as for volar derivs), whatever their COMPONENTs (lags in x; VOLAR's own) |
| `--polars` | `<FILE>` |  | Trim the run case with section polar tables (as volar trim --polars reads them and trims, from a fresh session) before its system is built, as volar modes --polars does |
| `--trim-each` |  |  | With --polars and --speed: trim each row again with the polars at its own speed and density, whose Reynolds numbers they read, instead of keeping the run case's trimmed state (slower: a trim a row; --cg always does) |
| `--crossings` |  |  | Under the table, the swept values at which a mode turns unstable, or stable again, found between the two rows by solving there, with the mode's name and frequency (crossings in the JSON), and those at which an oscillation parts into two real modes or two join into one, with their root (meetings); with --levels also those at which a mode changes its level (level_changes) |
| `--levels` | `<CAT,CLASS>` |  | Under the table, each mode's MIL-F-8785C level along the sweep for a flight-phase category and aircraft class (CAT,CLASS as for volar modes --levels, such as A,IIL), so that it shows between which values a mode changes it (levels and mode_levels in the JSON) |
| `--karman-tsien` |  |  | With --polars: the polar tables were measured at Mach 0; read them with the Karman-Tsien rule at the case's Mach number (each strip's cl taken back to Mach 0, cm corrected; VOLAR's own) |
| `--wave-drag` | `<KAPPA>` |  | Add Lock's wave drag, 20 (M - M_cr)^4 above each strip's Korn critical Mach number, to its profile drag (with --polars); KAPPA is Korn's technology factor, 0.87 conventional, 0.95 supercritical (VOLAR's own); with --json, cdw is its share of CD |
| `--kappa` | `<KAPPA>` |  | With --karman-tsien: the technology factor of the critical Mach checks (the warnings and the JSON's strip lists) without --wave-drag (default 0.87, a conventional section; VOLAR's own) |
| `--design` | `<NAME=VAL>` |  | Set a design variable (AVL's DELDES, which the geometry's DESIGN lines scale), as volar modes --design does; may be given once per design variable (they are zero otherwise, as in AVL) |
| `--trailing-legs` |  |  | Count the forces on the vortices' trailing legs along the surfaces too (AVL's option T in OPER's O menu, off there as here); a note on stderr says so, since AVL's listings have no line for it |
| `--no-profile-drag` |  |  | Leave out the strips' profile drag, the .avl file's CDCL polars (AVL's option V switched off); the run case's CDo stays |
| `--body-velocity` |  |  | Let the bound legs see the bodies' velocity as well as the vortices' (AVL's option N); without bodies nothing changes |
| `--json` |  |  | Print one JSON object instead of the table: the file, run file, case and swept parameter, the column names in order (columns) and each column's values at full precision (series; null where the table prints -), and with --polars the side file and the strips clamped at the trimmed state (clamped) |
| `-q`, `--quiet` |  |  | Leave out the .avl and .run files' warnings on stderr (errors are still printed) |
| `-o`, `--output` | `<FILE>` |  | Write the output (text or JSON) into this file instead of standard output; an existing file is refused unless --force |
| `--eig` | `<FILE>` |  | Also write the rows as AVL's eigenvalue file, each row a run case of its own, into this file: the MODE menu's D command draws them over its root-locus plot, the first 25 as AVL has no more run cases |
| `--force` |  |  | Replace an existing --output or --eig file |

## `volar polars`

Write each strip's polar over an alpha sweep (a VOLAR addition): the run case's state solved with the section polars beside the .avl file (NAME.polars) at each alpha, every strip's Reynolds and Mach number, alpha, cl, cd and cm with its table's cd and cm at that cl, as CSV

Usage: `volar polars [OPTIONS] --alpha <DEG,...> <FILE>`

| Argument | Meaning |
|----------|---------|
| `<FILE>` | The .avl file (with NAME.polars, the .run file, and the .mass file for the units, beside it) |

| Option | Value | Default | Meaning |
|--------|-------|---------|---------|
| `--case` | `<N\|all>` | `1` | The run case, from 1; its other variables stay at its state (trimmed from a fresh session when it needs trim). Or all, or a list of cases and ranges such as 1,3 or 2-4, each written as NAME_caseK.csv (K the case; .json with --json) into the folder --output names |
| `--run` | `<FILE>` |  | Read the run cases from this .run file instead of the one beside the .avl file |
| `--mass` | `<FILE>` |  | Read the mass, inertia, gravity, density and units from this .mass file instead of the one beside the .avl file |
| `--polars` | `<FILE>` |  | Read the section polars from this side file instead of NAME.polars beside the .avl file |
| `--trim-with-polars` |  |  | Trim a run case that needs it with the section polars, as volar trim --polars does, so that the sweep is about that state; without it the case is trimmed with the .avl file's own drag (VOLAR's own) |
| `--karman-tsien` |  |  | Read the section polars (the side file beside the .avl file or --polars FILE) with the Karman-Tsien rule at each strip's Mach number: the tables were measured at Mach 0 (VOLAR's own) |
| `--wave-drag` | `<KAPPA>` |  | Add Lock's wave drag, 20 (M - M_cr)^4 above each strip's Korn critical Mach number, to its profile drag; KAPPA is Korn's technology factor, 0.87 conventional, 0.95 supercritical (VOLAR's own); with --json, each alpha's cdw is its share of CD |
| `--critical-mach` |  |  | Add a last column mcr: each row's critical Mach number from Korn's equation (its cl, the strip's thickness ratio and quarter-chord sweep, a conventional section or --wave-drag's kappa; VOLAR's own); with --wave-drag also a column cdw, each row's Lock wave drag |
| `--kappa` | `<KAPPA>` |  | The technology factor of --critical-mach's mcr column without --wave-drag (default 0.87, a conventional section; 0.95 for a supercritical one; VOLAR's own) |
| `--strips` | `<LIST>` |  | Only these strips' rows (numbers from 1 and ranges, such as 1-3,7), in the order given |
| `--alpha` | `<DEG,...>` |  | The angles of attack (degrees), comma-separated |
| `--mach` | `<M>` |  | Use this Mach number instead of the run case's (the strips' Mach numbers for the polar lookups, and the trim) |
| `--beta` | `<DEG>` |  | Set every point's sideslip to this angle (degrees) instead of the run case's (a trimmed case keeps its other trimmed variables) |
| `--control` | `<NAME=DEG>` |  | Set a control's deflection on every point (degrees) instead of the run case's; may be given once per control |
| `--design` | `<NAME=VAL>` |  | Set a design variable (AVL's DELDES, which the geometry's DESIGN lines scale) on every point and in the trim; may be given once per design variable (they are zero otherwise, as in AVL) |
| `--timing` |  |  | Print on stderr how long each case's trim (when it needs one, else its setup) and sweep took |
| `-o`, `--output` | `<FILE\|DIR>` |  | Write the CSV (or the JSON) into this file instead of standard output; with several run cases, the folder for their files (made if missing) |
| `--parquet` | `<FILE>` |  | Also write one run case's CSV as a Parquet file (one column per CSV column, null where its cell is empty) |
| `--force` |  |  | Replace an existing --output or --parquet file (or case files in the folder) |
| `--json` |  |  | Write the sweep as JSON instead of CSV: one object per alpha with its strips (docs/schema/polars.schema.json) |
| `-q`, `--quiet` |  |  | Leave out the .avl and .run files' warnings on stderr (errors are still printed) |

## `volar stall`

The lift curve past stall (a VOLAR addition, docs/stall.md): every strip's lift held to its section polar by decambering, at each angle of attack in turn, as CSV: alpha, CL, the lattice's own CL, the profile drag, the pitching moment and the count of stalled strips

The largest CL and the angle where stall starts, found to 0.01 degrees between the angles given, follow on stderr. Each state starts from the one before, so angles that go up past stall and back down follow the stalled wing on the way down.

Usage: `volar stall [OPTIONS] --alpha <LIST> <FILE>`

| Argument | Meaning |
|----------|---------|
| `<FILE>` | The .avl file (with NAME.polars, the .run file, and the .mass file for the units, beside it) |

| Option | Value | Default | Meaning |
|--------|-------|---------|---------|
| `--case` | `<N>` | `1` | The run case, from 1; its other variables stay at its state (trimmed from a fresh session when it needs trim) |
| `--run` | `<FILE>` |  | Read the run cases from this .run file instead of the one beside the .avl file |
| `--mass` | `<FILE>` |  | Read the mass, inertia, gravity, density and units from this .mass file instead of the one beside the .avl file |
| `--polars` | `<FILE>` |  | Read the section polars from this side file instead of NAME.polars beside the .avl file |
| `--trim-with-polars` |  |  | Trim a run case that needs it with the section polars, as volar trim --polars does, so that the curve is about that state; without it the case is trimmed with the .avl file's own drag |
| `--karman-tsien` |  |  | The polar tables were measured at Mach 0; take them to the case's Mach number with the Karman-Tsien rule (lift and moment at the same angle; VOLAR's own) |
| `--kappa` | `<KAPPA>` |  | With --karman-tsien: the technology factor of the critical Mach check at the largest lift (the warnings and the JSON's strip lists; default 0.87, a conventional section; VOLAR's own) |
| `--alpha` | `<LIST>` |  | The angles of attack (degrees) in the order solved: numbers and ranges FROM:TO:COUNT, comma-separated, such as 0:20:21 or 0:20:41,20:0:41 for up and back down; start below stall |
| `--mach` | `<M>` |  | Use this Mach number instead of the run case's |
| `--beta` | `<DEG>` |  | Set the sideslip to this angle (degrees) instead of the run case's |
| `--control` | `<NAME=LIST>` |  | Set a control's deflection (degrees) instead of the run case's; may be given once per control. One control may have several, as --alpha takes them, such as flap=0:20:5 or flap=0,10,25: the table then has a row per deflection with the largest CL, its angle and the angle where stall starts |
| `--design` | `<NAME=VAL>` |  | Set a design variable (AVL's DELDES, which the geometry's DESIGN lines scale) on every state and in the trim; may be given once per design variable (they are zero otherwise, as in AVL) |
| `--induced-drag` |  |  | Add the induced drag of the strips' lift at every angle, CDind, from their wake in the Trefftz plane: past stall the lift along the span is another one and this drag may be several times the lattice's at the same CL. With CDvis it is the drag of the lifting surfaces, and a line on standard error gives their best glide, the largest CL/CD of the angles. In a table over deflections or --cg each row has its own, and with a mass and a gravity its least sink rate |
| `--other-drag` | `<CD>` |  | Count the drag of what has no strips, such as a fuselage or a landing gear, in the best glide too: the run case's CDo, or CD, on Sref, the same at every angle. Leave out of it what the sections' polars have; CDvis and CDind stay as they are |
| `--speed-polar` |  |  | Add the speed of the steady glide at every angle and its sink rate, the columns speed and sink, with the run case's mass, gravity and density or the mass file's: a glider's speed polar, in the units of the run case. Empty where no lift carries the weight. With several deflections or places only --json has them |
| `--own-speed` |  |  | Read each angle's polars at the Reynolds numbers of the speed that the airplane flies at there, a steady glide that carries its weight, instead of the run case's velocity; the column own_speed has that speed. An angle that carries no weight keeps the run case's. Needs its velocity, mass, gravity and density. For a side file with polars at several Reynolds numbers, or Mach numbers: at those of the speeds too, while the lattice keeps the run case's. Others don't change |
| `--damping` |  |  | Add the roll damping Clp and each control's rolling moment per degree, Cl_d(NAME), at every angle, in the stability axes of volar derivs: past stall both fall as strips stall. Then the yawing moments of the same roll and controls, Cnp and Cn_d(NAME), with the strips' drag, and both moments of a yaw rate, Clr and Cnr. For a whole airplane (iYsym 0); with several deflections or places only with --json |
| `--autorotation` |  |  | Add the steady roll rate p'b/2V that a dropped wing settles at (autorotation), at every angle, for the right wing dropped and for the left, the rate from which the roll drives itself, and the yawing moment in that roll (Cn_right, Cn_left; nose right positive); no value where every roll dies out. Quasi-steady: a steady roll at a constant angle, without a section's stall lag or a yaw rate. For a whole airplane (iYsym 0); with several deflections or places only with --json |
| `--cm-zero` | `<CONTROL[=MIN:MAX]>` |  | Have this control hold the pitching moment (Cm, about the run case's reference point) at zero at every angle, instead of staying at its deflection: the largest CL is then one that the airplane can hold. The deflection is the column trim(CONTROL); an angle where none up to 60 degrees does it has a message. With the control's stops, as in elevator=-25:15 (degrees), a line also tells the angles that it holds within them and the largest CL there |
| `--cg` | `<LIST>` |  | Put the center of gravity at this x (in the .avl file's lengths), as the run case's X_cg does, for the trim, the moments and --cm-zero; the mass and the inertia stay. Several, as --alpha takes them, such as 0.2:0.5:4: the table then has a row per place with the largest CL, its angle and the angle where stall starts |
| `--extend-polars` |  |  | Carry every section polar that ends past stall on to 90 degrees, with Viterna and Corrigan's formulas to a flat plate's lift and drag, so that an angle past the table's last row solves too. The rows of the tables stay, and a line on stderr says from which angle the polars are made up |
| `--refine` |  |  | Also look for the largest CL (or the first peak, where the lift climbs again past it) in steps of 0.05 deg about where the angles have it, so that it hardly depends on their step; the rows stay those of --alpha, and the number comes on stderr, in --json and in the tables over deflections or --cg. With the stops of --cm-zero also the largest CL that the control holds between them, with a stall upside down the least CL, and with --induced-drag the best glide and the least sink rate |
| `--at-cl` | `<LIST>` |  | Also look for the angle of attack at which the strips on their polars carry this lift coefficient, between the angles of --alpha: the one nearest to 0, so before the stall. It comes on stderr and in --json with the drag, the moment, how many strips stall and the deflection of --cm-zero's control there. Several, as --alpha takes them, such as 0.4,0.6,0.8 for several speeds: a line for each, and a list in --json |
| `--at-speed` | `<LIST>` |  | Also look for the angle of attack that carries the airplane in level flight at this speed (in the .mass file's units), as --at-cl does for the lift coefficient there: it comes from the run case's mass, gravity, density and bank angle, as volar trim --velocity takes them. The polars are read at the speed's own Reynolds numbers, and Mach number where they have several. Several, as --alpha takes them, such as 20:40:5: a line for each, and a list in --json |
| `-o`, `--output` | `<FILE>` |  | Write the table (or the JSON) into this file instead of standard output |
| `--force` |  |  | Replace an existing --output file |
| `--json` |  |  | Write JSON instead of CSV, with each state's stalled strips, the largest CL and the start of stall (docs/schema/stall.schema.json) |
| `-q`, `--quiet` |  |  | Leave out the .avl, .run and .polars files' warnings on stderr (errors and the summary, with the angles that have no solution, are still printed) |

## `volar sweep`

Run a sweep file (a VOLAR addition, docs/sweep.md): every point of its parameters (run-case values, controls, design variables and model paths such as WING.section2.chord) solved about its base run case, as CSV: the parameters, the output columns and an error column

The CSV goes to --output, else to the sweep file's csv key (beside the sweep file), else to standard output. A summary (points solved and failed, each column's range) follows on stderr. The sweep file's mass key names the mass file (there is no --mass here).

Usage: `volar sweep [OPTIONS] [FILE]`

| Argument | Meaning |
|----------|---------|
| `<FILE>` | The sweep file (TOML); its model, mass and run files are read relative to its folder |

| Option | Value | Default | Meaning |
|--------|-------|---------|---------|
| `--summary` | `<CSV>` |  | Instead of running a sweep, print the summary of a CSV it or volar grid wrote (points solved and failed, each column's range) on standard output, without solving again; - reads the CSV from standard input |
| `--json` |  |  | With --summary, --dry-run, --sensitivities or --rerun-failed (whose CSV then goes to a file): print it as one JSON object (see docs/cli-json.md) |
| `--where` | `<CONDITION>` |  | With --summary: of the CSV's rows only those that fit this condition, a column (or row, its number), one of < <= = >= > and a number, such as "Mach = 0.3"; several times: that fit all of them. --failed, --best and --first then look at these alone |
| `--failed` |  |  | With --summary: print only the CSV's failed rows (its header line and those lines, as in the file) instead of the summary |
| `--best` | `<COLUMN>` |  | With --summary: print only the row with this output's least value (the CSV's header line and that line, as in the file) instead of the summary; the first of equal rows |
| `--greatest` |  |  | With --best: the greatest value instead of the least |
| `--first` | `<COLUMN=VALUE>` |  | With --summary: print only the first row where this output reaches the value (equals it, or lies on the other side of it than the first solved row), such as past_mcr=0 |
| `--between` |  |  | With --first: print the parameter's value where a straight line from the row before meets the output's value, instead of the row (as CSV; --json gives both); with --best: where the parabola through the row and the two beside it is least or greatest, and the output there; one parameter must vary |
| `--per` | `<PARAMETER>` |  | With --best or --first: one row for each value of this parameter column |
| `--fast` |  |  | Solve each geometry's states in batches with a shared setup (equal to round-off) instead of each alone; overrides the file's fast key. Where the run case trims, or with section polars, every point is trimmed exactly and the sensitivities alone are fast |
| `--exact` |  |  | Solve each state alone (bit for bit volar solve's); overrides the file's fast key |
| `--progress` |  |  | Print the points solved so far on stderr as the sweep runs |
| `-o`, `--output` | `<FILE>` |  | Write the CSV into this file instead of the sweep file's csv key or standard output |
| `--parquet` | `<FILE>` |  | Also write the results as a Parquet file (one column per CSV column, null outputs in failed rows, an error column) |
| `--force` |  |  | Replace an existing output file |
| `--no-summary` |  |  | Leave out the summary on stderr (errors are still printed) |
| `-q`, `--quiet` |  |  | Leave out the .avl and .run files' warnings on stderr (errors are still printed) |
| `--dry-run` |  |  | Check the sweep file and print its points (a CSV of the parameters) and the files it reads, without solving |
| `--models` | `<DIR>` |  | Write each geometry of the points as an .avl file (model-1.avl, ...) into this folder, with its airfoil, mass and run files, so that AVL opens it, and models.csv naming every point's model, without solving |
| `--rerun-failed` | `<CSV>` |  | Solve again only the failed rows of a CSV this sweep file wrote and write the whole table with those rows replaced (to --output, the csv key with --force, or standard output); - reads the CSV from standard input |
| `--failed-parameters` | `<CSV>` |  | Print the failed points of a CSV this sweep file wrote as `[[parameter]]` tables (zip value lists) to paste into a sweep file, without solving; - reads the CSV from standard input |
| `--sensitivities` | `<PATH,...>` |  | Instead of running the sweep, print how the base run case's outputs change with these model paths (WING.section2.chord), as CSV: each path's value and step, then every output's derivative and its error bound. A case that trims is trimmed again on each side, and its trimmed variables follow. The word all takes every path of the model, and shape those that change the airplane's shape (not the references, spacings or gains). A path that moves few of the vortices is solved from the unedited model's factors, equal to round-off; --exact, or fast = false in the file, solves every one anew |
| `--tol` | `<TOL>` |  | With --sensitivities: halve each path's step until every error bound is within this fraction of its output (at most 8 times); without it the file's sensitivity_tol, or 1e-6 |
| `--columns` | `<NAME,...>` |  | With --sensitivities: print only these outputs' derivatives and bounds, in this order |
| `--sort` | `<NAME>` |  | With --sensitivities: the paths by how much this output changes for the same relative change of each path's value, the strongest first; a path at zero and one that failed come last |
| `--top` | `<N>` |  | With --sort: print only the N strongest paths |
| `--doubled` |  |  | With --sensitivities: each derivative and bound also at twice the model's vortex counts, beside the one at its own; where the two differ much, the number is the mesh's more than the airplane's (a surface with more than 25 vortices along the chord, or 250 strips, is refused) |

## `volar replay`

Feed an AVL keystroke file (what one types after starting avl FILE) through VOLAR's replays of AVL's OPER and MODE menus and print their terminal text (a VOLAR addition); a command VOLAR does not replay stops it with exit code 2

The mass file is the one beside the .avl file; the keystrokes' MASS command reads another, as in AVL (there is no --mass here). LOAD reads another .avl file and keeps the run cases and the mass file. A line the main menu has no command for is answered as AVL does, and a note on stderr gives the first one's number: a blank line too many in a menu sends the rest of the file there.

Usage: `volar replay [OPTIONS] <FILE> <KEYS>`

| Argument | Meaning |
|----------|---------|
| `<FILE>` | The .avl file (with the .run and .mass files beside it). Without a .run file, or with one that reads no run case, the replay starts from AVL's default run case, which takes the mass file's mass, inertia, gravity and density |
| `<KEYS>` | The keystroke file: oper and mode enter those menus, quit ends; - reads standard input |

| Option | Value | Default | Meaning |
|--------|-------|---------|---------|
| `--dir` | `<DIR>` |  | Name the files the menus save and read (OPER's S, F, W and listings to files, MODE's D, W and S) from this folder, made if missing, instead of the current one |
| `--polars` | `<FILE>` |  | Take the section polars of FILE into the forces of OPER's X and XX and of MODE from the start, as if the keystrokes had turned the O menu's PO switch on (VOLAR's own), and read them from FILE instead of NAME.polars beside the .avl file |
| `--check` | `<LOG>` |  | Compare the text with AVL's terminal log of the same keystrokes (from its first top-level prompt; from its first line with --start-up) and report the first difference (exit code 1) |
| `--start-up` |  |  | Print AVL's own start-up text first: its banner, what it says as it loads the .avl, .mass and .run files, and its top-level menu. Where AVL stops at a limit VOLAR does not have, or writes past its arrays, this stops with exit code 2 |
| `--round-off` |  |  | With --check: let a line differ in round-off numbers (below 1e-9 on both sides, one unit in AVL's last printed digit, or 15-digit numbers within 1e-12 relative); everything else stays exact |
| `--skip-mode-shapes` |  |  | With --check: let the numbers of MODE's eigenvector lines (the four lines after each "mode N:" line) differ, since an eigenvector's scale and sign are not unique; their labels stay exact. Eigenvalue lines stay exact, so two real modes listed in the other order (bd2 and bdc's later run cases) still differ |
| `--json` |  |  | With --check: print the verdict as one JSON object on standard output instead of the menus' text (docs/schema/replay.schema.json) |
| `--progress` |  |  | Print the commands (keystroke lines) read so far on stderr as the replay runs, a line for each whole percent |

## `volar airfoil`

Write a NACA 4- or 5-digit airfoil's coordinates, for an AFILE line of a .avl file (AVL's own NACA line knows 4 digits only) (a VOLAR addition)

Usage: `volar airfoil [OPTIONS] <DIGITS>`

| Argument | Meaning |
|----------|---------|
| `<DIGITS>` | The section's digits: 2412, 23012, or 23112 (reflexed) |

| Option | Value | Default | Meaning |
|--------|-------|---------|---------|
| `--thickness` | `<PERCENT>` |  | Thickness in percent of the chord (above 0, at most 40), in place of the last two digits', for a section between two numbered ones |
| `-o`, `--output` | `<FILE>` |  | Write the coordinates into this file instead of standard output |
| `--points` | `<N>` | `100` | Points on each of the upper and lower surfaces, cosine-spaced (2 to 150: AVL reads at most 300 in all) |
| `--closed-te` |  |  | Close the trailing edge; the published sections are open there, by 0.25 % of the chord for a 12 % section |
| `--force` |  |  | Replace an existing output file |

## `volar completions`

Print a completion script for a shell: volar's subcommands, options and their values, and the controls, design variables, surfaces, run cases and sweep columns of the files on the line (docs/cli-recipes.md has the lines that install it)

Usage: `volar completions <SHELL>`

| Argument | Meaning |
|----------|---------|
| `<SHELL>` | The shell: bash, elvish, fish, powershell or zsh |

