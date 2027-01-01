# `volar` exit codes

Every `volar` subcommand ends with one of three exit codes:

| Code | Meaning |
|------|---------|
| 0 | Done: the input was read and the job was done (warnings don't change this) |
| 1 | An input problem: a file that can't be read or written, a file AVL refuses, nothing to do with it, (`volar fmt --check`) a file that isn't in VOLAR's layout, or (`volar diff-mrf`) files that differ |
| 2 | A usage error: a missing or unknown argument, an option value that isn't allowed, or options that don't go together. Nothing is read or written. Also (`volar replay`) a keystroke that VOLAR's menu replays don't handle, named on standard error after the text before it, and (`volar check --avl-text`) a file whose AVL text VOLAR does not have in full |

`volar`, `volar help` and `--help`/`--version` print help or the version
and exit with 0; `volar` with no command prints the help on standard error
and exits with 2.

## Output that is not read, or can't be written

When the program that reads a command's output ends first
(`volar grid wing.avl --vary alpha=0:8:9 | head -3`), the rest of the output
is dropped without a message, and the exit code is the one the command has for
its work. Output that can't be written, such as to a full disk, is an error on
standard error, `volar: can't write the output: ...`, and exit code 1. The
same holds for a file that an option writes, whose name the message has; a
part of it that was written is removed, so that it can't pass for the whole.

## Every case

Each row below is run by a test (`crates/volar-cli/tests/exit_codes.rs`),
in order, in a copy of AVL's sample folder (`reference/avl-3.52/runs`) with
eleven extra files: `refused.avl`, whose only line is a title, so AVL
refuses it; `kept.avl`, a copy of `vanilla.avl`; `kept.avl.bak`, so
`volar fmt --write` can't keep its backup; and `stops.avl`, a copy of
`vanilla.avl` whose run-case file `stops.run` has a blank value, on which
AVL's start-up stops; and `fs.txt`, AVL's strip-force MRF file for
`vanilla` (`reference/outputs/vanilla/mrf/fs-1.txt`); and `oper.keys`,
AVL keystrokes that solve plane's run case 1 in OPER (`oper`, `x`, a
blank line, `quit`); and `polar.avl`, a copy of `test.avl`, with
`polar.run` and `polar.polars` (`tests/data/polars/test.run` and
`test.polars`) and the two section tables they name, `root.csv` and
`tip.csv`; and `untrim.avl` with `untrim.run` and `untrim.polars`, copies
of those whose run case trims alpha to a CL of 50, which no alpha reaches.

| Command line | What happens | Code |
|--------------|--------------|------|
| `volar --help` | Prints the help | 0 |
| `volar --version` | Prints the version | 0 |
| `volar help stl` | Prints the help of `volar stl` | 0 |
| `volar` | No command: the help, on standard error | 2 |
| `volar frobnicate` | Unknown command | 2 |
| `volar check vanilla.avl` | Loads, with warnings or without | 0 |
| `volar check --json --controls --limits vanilla.avl` | Loads, as JSON | 0 |
| `volar check missing.avl` | The file can't be read | 1 |
| `volar check refused.avl` | AVL refuses the file | 1 |
| `volar check --json refused.avl` | AVL refuses the file (the JSON says so) | 1 |
| `volar check stops.avl` | Loads, but AVL stops on the blank value in `stops.run` | 1 |
| `volar check --json stops.avl` | Loads; AVL would stop on its `.run` file (the JSON's `run.error`) | 1 |
| `volar check vanilla.avl testdes.avl` | Two files that load | 0 |
| `volar check vanilla.avl refused.avl` | The worst of the files' codes | 1 |
| `volar check vanilla.avl testdes.avl --avl-text` | AVL's text is one file's | 2 |
| `volar check --avl-text vanilla.avl` | Prints AVL's own text of the load | 0 |
| `volar check --avl-text refused.avl` | AVL refuses the file | 1 |
| `volar check --avl-text --json vanilla.avl` | The text has no JSON form | 2 |
| `volar check` | No file given | 2 |
| `volar check --frobnicate vanilla.avl` | Unknown option | 2 |
| `volar mass bd.mass` | Prints the mass summary | 0 |
| `volar mass --json bd.mass` | The summary as JSON | 0 |
| `volar mass missing.mass` | The file can't be read | 1 |
| `volar mass bd.mass b737.mass` | Two files | 2 |
| `volar fmt vanilla.avl` | Prints the file in VOLAR's layout | 0 |
| `volar fmt --check vanilla.avl` | The file isn't in VOLAR's layout | 1 |
| `volar fmt --write vanilla.avl` | Rewrites the file, keeping `vanilla.avl.bak` | 0 |
| `volar fmt --check vanilla.avl` | The file is now in VOLAR's layout | 0 |
| `volar fmt --write vanilla.avl` | Nothing to change | 0 |
| `volar fmt --write kept.avl` | Refused: `kept.avl.bak` already exists | 1 |
| `volar fmt refused.avl` | AVL refuses the file | 1 |
| `volar fmt --check --write vanilla.avl` | Options that don't go together | 2 |
| `volar runcases b737.run` | Lists b737's run cases | 0 |
| `volar runcases vanilla.run --avl b737.avl` | `vanilla.run` names controls `b737.avl` doesn't have: warnings, still listed | 0 |
| `volar runcases b737.run --mset` | With `b737.mass`'s numbers in every case | 0 |
| `volar runcases vanilla.run --mset` | There is no `vanilla.mass` | 1 |
| `volar runcases missing.run` | The `.run` file can't be read | 1 |
| `volar runcases refused.run` | AVL refuses `refused.avl`, the configuration it is read with | 1 |
| `volar runcases` | No file given | 2 |
| `volar stl vanilla.avl -o vanilla.stl` | Writes the STL | 0 |
| `volar stl vanilla.avl --format vtk --scale 0.0254 --info` | Writes `vanilla.vtk` | 0 |
| `volar stl plane.avl` | Nothing in the file can be meshed | 1 |
| `volar stl vanilla.avl --scale m` | No `vanilla.mass` for the scale | 1 |
| `volar stl refused.avl` | AVL refuses the file | 1 |
| `volar stl missing.avl` | The file can't be read | 1 |
| `volar stl vanilla.avl -o no-folder/vanilla.stl` | The output can't be written | 1 |
| `volar stl vanilla.avl --chord-points 1` | Too few chord points | 2 |
| `volar stl vanilla.avl --body-points 2` | Too few body points | 2 |
| `volar stl vanilla.avl --sharp-te=-1` | A negative fraction | 2 |
| `volar stl vanilla.avl --scale 0` | A scale that isn't positive | 2 |
| `volar stl vanilla.avl --format ply` | Unknown format | 2 |
| `volar stl vanilla.avl --ascii --format obj` | `--ascii` is for STL only | 2 |
| `volar stl vanilla.avl --info --json` | Writes the STL and prints its facts as JSON | 0 |
| `volar stl vanilla.avl --json` | `--json` goes with `--info` | 2 |
| `volar diff-mrf fs.txt fs.txt` | The files agree | 0 |
| `volar diff-mrf fs.txt vanilla.avl` | The files differ (here in their line counts) | 1 |
| `volar diff-mrf fs.txt missing.txt` | A file can't be read | 1 |
| `volar diff-mrf fs.txt` | Only one file given | 2 |
| `volar diff-mrf fs.txt fs.txt --tol=-1` | A negative tolerance | 2 |
| `volar diff-mrf fs.txt fs.txt --tol 1e-10 --tol 1e-6` | `--tol` given twice | 2 |
| `volar compare cases.json cases.json` | Prints both files' numbers and their changes, none here | 0 |
| `volar compare cases.json cases.json --case 2 --strips` | Prints run case 2's, with each strip's | 0 |
| `volar compare cases.json cases.json --changed` | Says that no number differs | 0 |
| `volar compare cases.json cases.json --changed --json` | The JSON always has every number | 2 |
| `volar compare cases.json missing.json` | A file can't be read | 1 |
| `volar compare vanilla.avl cases.json` | A file that isn't a `volar solve --json` file | 1 |
| `volar compare cases.json cases.json --case 99` | No such run case | 1 |
| `volar compare cases.json` | Only one file given | 2 |
| `volar compare table.csv table.csv --changed` | Two tables of `volar grid`: says that no number differs | 0 |
| `volar compare table.csv cases.json` | A table and a solve's file | 1 |
| `volar compare table.csv other.csv` | Tables at other angles | 1 |
| `volar compare table.csv table.csv --strips` | An option for solves only | 1 |
| `volar solve testdes.avl` | Prints the total forces of run case 1 | 0 |
| `volar solve vanilla.avl` | Trims run case 1 and prints its total forces | 0 |
| `volar solve plane.avl --convergence` | Prints how far CL and CDind are from a fine mesh's too | 0 |
| `volar trim plane.avl --cl 0.4 --convergence` | Prints them at the trimmed state | 0 |
| `volar trim plane.avl --cl 0.4 --trim-convergence` | Prints how far its alpha and deflections are from a fine mesh's | 0 |
| `volar trim bd.avl --cl 4.267 --case 1 --trim-convergence` | Trims, but not with twice the vortices | 1 |
| `volar solve plane.avl --alpha 4 --control aileron=10 --whole-angles` | Prints the totals with the aileron turned by its whole angle beside AVL's | 0 |
| `volar trim plane.avl --cl 1 --cm-zero elevator --whole-angles` | Prints the trim with the elevator turned by its whole angle beside AVL's | 0 |
| `volar trim polar.avl --polars stall.polars --decamber` | Prints which strips stall at the trimmed state | 0 |
| `volar trim polar.avl --polars stall.polars --decamber --extend-polars` | Also carries the polars on past their last angle | 0 |
| `volar solve polar.avl --polars stall.polars --extend-polars` | `--extend-polars` needs `--decamber` | 2 |
| `volar trim plane.avl --cl 1 --decamber` | `--decamber` needs `--polars` | 2 |
| `volar solve d81.avl --convergence` | Twice the fuselage's 32 chordwise vortices is over AVL's 50 | 1 |
| `volar solve testdes.avl --case 2` | No run case 2 | 1 |
| `volar solve stops.avl` | AVL stops on the blank value in `stops.run` | 1 |
| `volar solve testdes.avl --case 0` | Run cases count from 1 | 2 |
| `volar solve circle.avl --case all` | Every run case is solved | 0 |
| `volar solve bd.avl --case all` | Trims and prints every run case | 0 |
| `volar solve circle.avl --alpha 3 --mach 0.2` | Solves run case 1 at alpha 3 and Mach 0.2 | 0 |
| `volar solve circle.avl --control flap=2` | `circle.avl` has no control named `flap` | 1 |
| `volar solve circle.avl --alpha nan` | Not a finite number | 2 |
| `volar solve test.avl --json` | Prints run case 1 as JSON | 0 |
| `volar solve vanilla.avl --json` | Prints trimmed run case 1 as JSON | 0 |
| `volar solve test.avl --json --strips` | `--json` replaces the text listings | 2 |
| `volar solve testdes.avl --mrf testdes.avl` | The folder for the MRF files can't be made (a file has that name) | 1 |
| `volar derivs testdes.avl --body` | Prints the total forces and geometry-axis derivatives of run case 1 | 0 |
| `volar derivs vanilla.avl --case 6` | No run case 6 | 1 |
| `volar derivs testdes.avl --case 0` | Run cases count from 1 | 2 |
| `volar hinge testdes.avl` | Prints AVL's (empty) hinge-moment table of run case 1 | 0 |
| `volar hinge b737.avl --case 2` | No run case 2 | 1 |
| `volar hinge testdes.avl --case 0` | Run cases count from 1 | 2 |
| `volar modes plane.avl` | Prints the eigenvalues of every run case | 0 |
| `volar modes plane.avl --case 2` | No run case 2 | 1 |
| `volar modes plane.avl --case 0` | Run cases count from 1 | 2 |
| `volar trim plane.avl` | Trims run case 1 and prints the iteration listing and total forces | 0 |
| `volar trim plane.avl --case 3` | No run case 3 | 1 |
| `volar trim plane.avl --case 0` | Run cases count from 1 | 2 |
| `volar shear testdes.avl` | Prints AVL's shear and bending-moment listing of run case 1 | 0 |
| `volar shear b737.avl --case 2` | No run case 2 | 1 |
| `volar shear testdes.avl --case 0` | Run cases count from 1 | 2 |
| `volar run vanilla.run` | Prints the total forces of each of vanilla's run cases | 0 |
| `volar run nosuch.run --avl vanilla.avl` | The run-case file can't be read | 1 |
| `volar run` | The .run file is missing | 2 |
| `volar loads test.avl` | Writes the load of every vortex of test's run case 1 as CSV | 0 |
| `volar loads test.avl --case 9` | test.run has no run case 9 | 1 |
| `volar loads test.avl --q=-1` | A negative dynamic pressure | 2 |
| `volar loads vanilla.avl --json --case all` | Several run cases need `--output DIR` for their JSON files | 1 |
| `volar loads vanilla.avl --resultant --case all` | Several run cases need `--output DIR` | 1 |
| `volar loads polar.avl --json --polars missing.polars` | The side file can't be read | 1 |
| `volar loads polar.avl --design twist=1` | polar.avl has no design variables | 1 |
| `volar loads design.avl --design camber=1` | design.avl has no design variable named camber (only twist) | 1 |
| `volar survey vanilla.avl --line=-1,0,1:4,0,1:6` | Prints the flow survey at six points above vanilla | 0 |
| `volar survey vanilla.avl --points missing.txt` | The points file can't be read | 1 |
| `volar survey vanilla.avl --line=-1,0,1:4,0,1:6 --case 9` | vanilla.run has no run case 9 | 1 |
| `volar survey vanilla.avl` | No points are given | 2 |
| `volar survey vanilla.avl --line=-1,0,1:4,0,1:1` | A line has at least two points | 2 |
| `volar survey vanilla.avl --line=-1,0,1:4,0,1:6 --case all` | Several run cases need `--output DIR` | 1 |
| `volar survey design.avl --line=0,0,1:1,0,1:2 --design camber=1` | design.avl has no design variable named camber (only twist) | 1 |
| `volar pressures vanilla.avl` | Prints the pressures on vanilla's surfaces | 0 |
| `volar pressures vanilla.avl --case 9` | vanilla.run has no run case 9 | 1 |
| `volar pressures vanilla.avl --case 1,2` | Several run cases need `--output DIR` | 1 |
| `volar pressures vanilla.avl --format dat` | No such format | 2 |
| `volar pressures design.avl --design camber=1` | design.avl has no design variable named camber (only twist) | 1 |
| `volar run polar.run --design twist=1` | polar.avl has no design variables | 1 |
| `volar run design.run --design camber=1` | design.avl has no design variable named camber (only twist) | 1 |
| `volar solve polar.avl --design twist=1` | polar.avl has no design variables | 1 |
| `volar solve design.avl --design camber=1` | design.avl has no design variable named camber (only twist) | 1 |
| `volar derivs polar.avl --design twist=1` | polar.avl has no design variables | 1 |
| `volar derivs design.avl --design camber=1` | design.avl has no design variable named camber (only twist) | 1 |
| `volar hinge polar.avl --design twist=1` | polar.avl has no design variables | 1 |
| `volar hinge design.avl --design camber=1` | design.avl has no design variable named camber (only twist) | 1 |
| `volar trim polar.avl --design twist=1` | polar.avl has no design variables | 1 |
| `volar trim design.avl --design camber=1` | design.avl has no design variable named camber (only twist) | 1 |
| `volar shear polar.avl --design twist=1` | polar.avl has no design variables | 1 |
| `volar shear design.avl --design camber=1` | design.avl has no design variable named camber (only twist) | 1 |
| `volar grid polar.avl --vary alpha=0:2:2 --design twist=1` | polar.avl has no design variables | 1 |
| `volar grid design.avl --vary alpha=0:2:2 --design camber=1` | design.avl has no design variable named camber (only twist) | 1 |
| `volar grid test.avl --vary alpha=0:4:3` | Prints the forces of test's run case 1 at three angles of attack | 0 |
| `volar grid test.avl --vary nosuch=0:1:2` | test.avl has no control named nosuch | 1 |
| `volar grid test.avl --vary alpha=0:4` | The range needs a count | 2 |
| `volar response plane.avl --control elevator --step 1` | Prints run case 1's time history after an elevator step, as CSV | 0 |
| `volar response plane.avl --control flap --step 1` | plane.avl has no control named flap | 1 |
| `volar response design.avl --control elevator --step 1 --design camber=1` | design.avl has no design variable named camber (only twist) | 1 |
| `volar response plane.avl --gust w` | --step is missing | 2 |
| `volar response plane.avl --gust v --step 1 --damper rudder:r=-0.5 --washout 2` | Prints the time history after a side gust with a yaw damper at work | 0 |
| `volar response plane.avl --gust v --step 1 --damper flap:r=-0.5` | plane.avl has no control named flap | 1 |
| `volar response plane.avl --gust v --step 1 --damper rudder:q=-0.5` | The rudder does not move the pitch rate, so there is no loop | 1 |
| `volar response plane.avl --gust v --step 1 --damper r=-0.5` | The control's name is missing | 2 |
| `volar bode plane.avl --control elevator` | Prints the gain and phase of run case 1's states to a sine of the elevator, as CSV | 0 |
| `volar bode plane.avl --control elevator --summary` | Prints each state's largest gain and bandwidth instead | 0 |
| `volar bode plane.avl --control elevator --loop q=-0.5` | Prints the gain and phase margins of a pitch damper's loop instead | 0 |
| `volar bode plane.avl --control elevator --loop q=-0.5 --servo 0.05` | The same with a servo that lags behind the damper | 0 |
| `volar bode plane.avl --control elevator --servo 0.05` | A servo needs a damper's loop, --loop | 2 |
| `volar response plane.avl --gust v --step 1 --damper rudder:r=-0.5 --servo 0.05` | Prints the time history with a yaw damper whose rudder lags behind it | 0 |
| `volar bode plane.avl --control elevator --loop r=1` | plane.avl's elevator does not move its yaw rate | 1 |
| `volar bode plane.avl --control elevator --loop q=0` | A gain of zero makes no loop | 2 |
| `volar bode plane.avl --control flap` | plane.avl has no control named flap | 1 |
| `volar bode design.avl --gust w --design camber=1` | design.avl has no design variable named camber (only twist) | 1 |
| `volar bode plane.avl` | Neither --control nor --gust is given | 2 |
| `volar bode plane.avl --gust w --frequency 0,1` | A frequency must be above zero | 2 |
| `volar locus plane.avl --speed 10:30:5` | Prints run case 1's eigenvalues at five speeds | 0 |
| `volar locus design.avl --speed 10:20:5 --design camber=1` | design.avl has no design variable named camber (only twist) | 1 |
| `volar locus plane.avl --speed 10:30:5 --crossings` | Prints the eigenvalues, then where a mode turns unstable or stable | 0 |
| `volar locus plane.avl --speed 10:30:5 --levels B,I` | Prints the eigenvalues, then each mode's MIL-F-8785C level along the sweep | 0 |
| `volar locus plane.avl --speed 10:30:5 --levels B,I --crossings` | Prints the eigenvalues, then where a mode turns unstable or changes its level | 0 |
| `volar locus plane.avl --speed 10:30:5 --levels D,I` | The category is none of A, B and C | 2 |
| `volar locus plane.avl --cg 0:0.5:3` | Trims run case 1 with its center of gravity at three places, then prints the root locus | 0 |
| `volar locus plane.avl --cg 0:1e6:2` | Run case 1 has no trim at the second place | 1 |
| `volar locus plane.avl --cg 0:0.5:3 --crossings` | Prints the eigenvalues, then the center of gravity at which a mode turns unstable | 0 |
| `volar locus plane.avl --mass 0:1:2` | SYSMAT refuses a zero mass | 1 |
| `volar locus plane.avl --control elevator --loop q=-1:0:11` | Prints the eigenvalues with a pitch damper at eleven gains | 0 |
| `volar locus plane.avl --control elevator --loop r=-1:0:11` | plane.avl's elevator does not move its yaw rate | 1 |
| `volar locus plane.avl --loop q=-1:0:11` | A damper needs its control | 2 |
| `volar locus plane.avl --control elevator --loop q=-1:0:11 --servo 0.05` | The same with a servo that lags behind the damper | 0 |
| `volar locus plane.avl --speed 10:30 --servo 0.05` | A servo needs a damper's loop, --loop | 2 |
| `volar locus plane.avl --speed 10:30` | The sweep needs a count | 2 |
| `volar polars polar.avl --alpha 0,2` | Writes every strip's polar at alpha 0 and 2 as CSV | 0 |
| `volar polars vanilla.avl --alpha 1` | vanilla.avl has no `vanilla.polars` beside it | 1 |
| `volar polars vanilla.avl` | The sweep needs `--alpha` | 2 |
| `volar polars polar.avl --alpha 0 --case all` | Several run cases need `--output DIR` | 1 |
| `volar polars polar.avl --alpha 0 --run missing.run` | The `--run` file can't be read | 1 |
| `volar polars polar.avl --alpha 0 --trim-with-polars` | Trims the case with the polars before the sweep | 0 |
| `volar polars polar.avl --alpha 0 --strips 99` | polar.avl has 41 strips, not 99 | 1 |
| `volar polars polar.avl --alpha 0 --strips 3-1` | The strip range goes down | 2 |
| `volar polars polar.avl --alpha 0 --control slat=1` | polar.avl has no control named slat | 1 |
| `volar polars polar.avl --alpha 0 --polars missing.polars` | The `--polars` side file can't be read | 1 |
| `volar modes polar.avl --design twist=1` | polar.avl has no design variables | 1 |
| `volar modes design.avl --design camber=1` | design.avl has no design variable named camber (only twist) | 1 |
| `volar polars polar.avl --alpha 0 --design twist=1` | polar.avl has no design variables | 1 |
| `volar polars design.avl --alpha 0 --design camber=1` | design.avl has no design variable named camber (only twist) | 1 |
| `volar polars polar.avl --alpha 0 --design twist` | `--design` needs NAME=VAL | 2 |
| `volar stall polar.avl --polars stall.polars --alpha 0:12:3` | Writes the lift curve past stall as CSV | 0 |
| `volar stall polar.avl --polars stall.polars --alpha 0 --autorotation` | Adds the steady roll rates of a dropped wing; none at an angle is no failure | 0 |
| `volar stall polar.avl --polars stall.polars --alpha 0,28` | At alpha 28 a strip is past its polar's last row; the table is written | 1 |
| `volar stall polar.avl --polars stall.polars --alpha 0,4 --control flap=0:10:3` | Writes a row per deflection of the flap | 0 |
| `volar stall polar.avl --polars stall.polars --alpha 0 --trim-with-polars` | Trims the case with the polars before the sweep | 0 |
| `volar stall vanilla.avl --alpha 1` | vanilla.avl has no `vanilla.polars` beside it | 1 |
| `volar stall polar.avl --polars stall.polars` | The sweep needs `--alpha` | 2 |
| `volar replay plane.avl oper.keys` | Prints OPER's text for the keystrokes | 0 |
| `volar replay plane.avl missing.keys` | The keystroke file can't be read | 1 |
| `volar replay plane.avl wide.keys` | The keystroke file is UTF-16 text | 1 |
| `volar replay plane.avl` | The keystroke file is missing | 2 |
| `volar replay plane.avl w.keys --dir wfiles --check w.log --round-off` | AVL's log of the same keystrokes matches apart from round-off numbers | 0 |
| `volar replay plane.avl w.keys --dir wfiles --check w.log` | The same log, byte for byte: the trim steps' round-off numbers differ | 1 |
| `volar replay plane.avl oper.keys --round-off` | `--round-off` without `--check` | 2 |
| `volar replay plane.avl w.keys --dir wfiles --check w.log --round-off --skip-mode-shapes` | The same log with MODE's eigenvector numbers left out too | 0 |
| `volar replay plane.avl oper.keys --skip-mode-shapes` | `--skip-mode-shapes` without `--check` | 2 |
| `volar replay plane.avl oper.keys --json` | `--json` without `--check` | 2 |
| `volar replay plane oper.keys --start-up` | AVL's start-up text first; plane.avl is found without its `.avl` | 0 |
| `volar replay limits.avl oper.keys --start-up` | AVL stops at an airfoil of 300 points, which VOLAR reads | 2 |
| `volar airfoil 23012` | Prints NACA 23012's coordinates | 0 |
| `volar airfoil 4012` | No such section: a camber without its position | 1 |
| `volar airfoil 23012 -o plane.avl` | `plane.avl` exists and there is no `--force` | 1 |
| `volar airfoil 23012 --points 151` | More points than AVL reads | 2 |
| `volar completions bash` | Prints the bash completion script | 0 |
| `volar completions tcsh` | Not a shell it knows | 2 |
| `volar grid polar.avl --polars polar.polars --fast --vary alpha=0:2:2` | `--polars` needs the full solve, not `--fast` | 2 |
| `volar solve polar.avl --polars missing.polars` | The side file can't be read | 1 |
| `volar trim polar.avl --polars missing.polars` | The side file can't be read | 1 |
| `volar modes plane.avl --table --cg-margin` | Prints each case's modes and how far aft its CG can move | 0 |
| `volar modes plane.avl --apparent-about-cg` | Lists the modes with the air's apparent inertia about the CG | 0 |
| `volar modes plane.avl --apparent-about-cg --approximate` | The approximate system has no apparent mass | 2 |
| `volar modes bd2.avl --fresh` | Lists the modes, each run case trimmed on its own | 0 |
| `volar modes bd2.avl --fresh --polars x.polars` | The polars trim each case on its own already | 2 |
| `volar modes plane.avl --closed-forms` | The closed forms need `--table` or `--json` | 2 |
| `volar modes plane.avl --table --closed-forms` | Prints each case's modes and the textbook's closed form of each beside it | 0 |
| `volar modes plane.avl --shapes` | The shapes need `--table` or `--json` | 2 |
| `volar modes plane.avl --table --shapes` | Prints each case's modes and how much and how late each state moves in them | 0 |
| `volar modes plane.avl --cg-margin` | The margin needs `--table` or `--json` | 2 |
| `volar modes plane.avl --table --margins 1,0` | Prints each case's modes and how far each derivative can shrink before one crosses | 0 |
| `volar modes plane.avl --table --margins 1` | A range needs two scales | 2 |
| `volar modes polar.avl --polars polar.polars` | Trims each run case with the polars, then prints its eigenvalues | 0 |
| `volar modes polar.avl --polars missing.polars` | The side file can't be read | 1 |
| `volar modes untrim.avl --polars untrim.polars` | Run case 1's trim with the polars fails (its CL of 50 needs alpha past 90 degrees) | 1 |
| `volar modes polar.avl --polars polar.polars --approximate` | `--polars` builds the full system only | 2 |
| `volar response polar.avl --polars polar.polars --control elevator --step 1` | Trims each run case with the polars, then prints its time response | 0 |
| `volar response polar.avl --polars missing.polars --control elevator --step 1` | The side file can't be read | 1 |
| `volar response untrim.avl --polars untrim.polars --control elevator --step 1` | Run case 1's trim with the polars fails | 1 |
| `volar response polar.avl --polars polar.polars --control elevator --step 1 --approximate` | `--polars` builds the full system only | 2 |
| `volar bode polar.avl --polars polar.polars --control elevator` | Trims each run case with the polars, then prints its gains and phases | 0 |
| `volar bode polar.avl --polars missing.polars --control elevator` | The side file can't be read | 1 |
| `volar bode untrim.avl --polars untrim.polars --control elevator` | Run case 1's trim with the polars fails | 1 |
| `volar bode polar.avl --polars polar.polars --control elevator --approximate` | `--polars` builds the full system only | 2 |
| `volar locus polar.avl --polars polar.polars --speed 10:20:5` | Trims the run case with the polars, then prints the root locus | 0 |
| `volar locus polar.avl --polars polar.polars --speed 10:20:5 --trim-each` | Trims each speed's state with the polars, then prints the root locus | 0 |
| `volar locus polar.avl --polars polar.polars --speed 10:20:5 --trim-each --crossings` | A crossing is found at the run case's own trim | 2 |
| `volar locus polar.avl --speed 10:20:5 --trim-each` | `--trim-each` needs `--polars` | 2 |
| `volar locus polar.avl --polars missing.polars --speed 10:20:5` | The side file can't be read | 1 |
| `volar locus untrim.avl --polars untrim.polars --speed 10:20:5` | Run case 1's trim with the polars fails | 1 |
| `volar locus polar.avl --polars polar.polars --speed 10:20:5 --approximate` | `--polars` builds the full system only | 2 |
| `volar derivs polar.avl --polars missing.polars` | The side file can't be read | 1 |
| `volar hinge polar.avl --polars missing.polars` | The side file can't be read | 1 |
| `volar shear polar.avl --polars missing.polars` | The side file can't be read | 1 |
| `volar loads polar.avl --polars missing.polars` | The side file can't be read | 1 |
| `volar loads polar.avl --polars polar.polars -q` | Writes the loads without the files' warnings | 0 |
| `volar run polar.avl --polars missing.polars` | The side file can't be read | 1 |
| `volar grid polar.avl --polars missing.polars --vary alpha=0:2:2` | The side file can't be read | 1 |
| `volar fmt vanilla.avl -q` | Prints the file in VOLAR's layout without its warnings | 0 |
| `volar fmt refused.avl -q` | AVL refuses the file; `-q` keeps the error | 1 |
| `volar stl vanilla.avl -q` | Writes vanilla.stl without the file's warnings | 0 |
| `volar solve vanilla.avl -q` | Solves without the files' warnings | 0 |
| `volar solve refused.avl -q` | AVL refuses the file; `-q` keeps the error | 1 |
| `volar derivs vanilla.avl -q` | Prints the derivatives without the files' warnings | 0 |
| `volar hinge vanilla.avl -q` | Prints the hinge moments without the files' warnings | 0 |
| `volar modes vanilla.avl -q` | Prints the eigenvalues without the files' warnings | 0 |
| `volar trim vanilla.avl -q` | Trims without the files' warnings | 0 |
| `volar shear vanilla.avl -q` | Prints the shear and bending moments without the files' warnings | 0 |
| `volar run vanilla.run -q` | Runs every case without the files' warnings | 0 |
| `volar survey vanilla.avl --line=-1,0,1:4,0,1:6 -q` | Prints the flow survey without the files' warnings | 0 |
| `volar pressures vanilla.avl -q` | Prints the pressures without the files' warnings | 0 |
| `volar grid vanilla.avl --vary alpha=0:2:2 -q` | Solves the grid without the files' warnings | 0 |
| `volar response vanilla.avl --control elevator --step 1 -q` | Prints the time response without the files' warnings | 0 |
| `volar bode vanilla.avl --control elevator -q` | Prints the gains and phases without the files' warnings | 0 |
| `volar locus vanilla.avl --speed 10:20:5 -q` | Prints the root locus without the files' warnings | 0 |
| `volar polars polar.avl --alpha 0 -q` | Writes the strips' polars without the files' warnings | 0 |
| `volar stall polar.avl --polars stall.polars --alpha 0 -q` | Writes the lift curve without the files' warnings | 0 |
| `volar sweep plane.sweep.toml -q --no-summary` | Prints the sweep's CSV without the model's warnings (`plane.sweep.toml` sweeps plane's alpha over 0 and 2) | 0 |

## Files that exist already

What each option that writes a file does when that file is there already.
"Refused" is exit code 1 with nothing written and nothing changed, and
`--force` replaces the file; "replaced" is done without asking. Each row is
run by a test (`crates/volar-cli/tests/existing_files.rs`), twice, in the same
folder as above.

| Command line | Writes | A file of that name |
|--------------|--------|---------------------|
| `volar stl vanilla.avl -o wing.stl` | `wing.stl` | replaced |
| `volar solve vanilla.avl -o ft.txt` | `ft.txt` | refused |
| `volar solve vanilla.avl --mrf solved` | `solved/ft-1.txt` | refused |
| `volar derivs vanilla.avl -o st.txt` | `st.txt` | refused |
| `volar derivs vanilla.avl --mrf st.mrf` | `st.mrf` | refused |
| `volar hinge vanilla.avl -o hm.txt` | `hm.txt` | refused |
| `volar hinge vanilla.avl --mrf hm.mrf` | `hm.mrf` | refused |
| `volar modes plane.avl -o modes.txt` | `modes.txt` | refused |
| `volar modes plane.avl --eig plane.eig` | `plane.eig` | refused |
| `volar modes plane.avl --locus roots.csv` | `roots.csv` | refused |
| `volar modes plane.avl --system plane.sys` | `plane.sys` | refused |
| `volar modes plane.avl --case 1 --animate frames` | `frames/plane_mode1.csv` | refused |
| `volar trim vanilla.avl -o trim.txt` | `trim.txt` | refused |
| `volar trim vanilla.avl --mrf trimmed` | `trimmed/ft-1.txt` | refused |
| `volar shear vanilla.avl -o vm.txt` | `vm.txt` | refused |
| `volar shear vanilla.avl --mrf vm.mrf` | `vm.mrf` | refused |
| `volar run vanilla.run -o run.txt` | `run.txt` | refused |
| `volar loads vanilla.avl -o loads.csv` | `loads.csv` | refused |
| `volar loads vanilla.avl --case 1,2 -o loads` | `loads/vanilla_case2.csv` | refused |
| `volar survey vanilla.avl --line=-1,0,1:4,0,1:6 -o survey.txt` | `survey.txt` | refused |
| `volar pressures vanilla.avl -o cp.csv` | `cp.csv` | refused |
| `volar pressures vanilla.avl --case 1,2 -o pressures` | `pressures/vanilla_case2.csv` | refused |
| `volar grid vanilla.avl --vary alpha=0:2:2 -o grid.csv` | `grid.csv` | refused |
| `volar grid vanilla.avl --vary alpha=0:2:2 --parquet grid.parquet` | `grid.parquet` | refused |
| `volar response vanilla.avl --control elevator --step 1 -o step.txt` | `step.txt` | refused |
| `volar bode vanilla.avl --control elevator -o bode.txt` | `bode.txt` | refused |
| `volar locus vanilla.avl --speed 10:20:5 -o speeds.txt` | `speeds.txt` | refused |
| `volar locus vanilla.avl --speed 10:20:5 --eig speeds.eig` | `speeds.eig` | refused |
| `volar polars polar.avl --alpha 0 -o strips.csv` | `strips.csv` | refused |
| `volar polars polar.avl --alpha 0 --case all -o strips` | `strips/polar_case1.csv` | refused |
| `volar polars polar.avl --alpha 0 --parquet strips.parquet` | `strips.parquet` | refused |
| `volar stall polar.avl --polars stall.polars --alpha 0 -o lift.csv` | `lift.csv` | refused |
| `volar sweep plane.sweep.toml -o sweep.csv` | `sweep.csv` | refused |
| `volar sweep plane.sweep.toml --parquet sweep.parquet` | `sweep.parquet` | refused |
| `volar sweep plane.sweep.toml --models models` | `models/model-1.avl` | refused |
| `volar airfoil 2412 -o naca2412.dat` | `naca2412.dat` | refused |
| `volar compare grid.csv grid.csv -o change.csv` | `change.csv` | refused |

`volar sweep --models` needs the folder to be there, and leaves a model that
has the same text already alone. `volar stl` says which it did ("wrote" or "replaced"). `volar fmt --write`
rewrites its own input and refuses when `FILE.bak`, where it keeps the
original, exists. The keystrokes of `volar replay` are asked before they
replace a file, as AVL asks.
