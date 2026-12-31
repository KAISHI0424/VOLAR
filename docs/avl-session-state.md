# AVL session state that VOLAR does not carry over

AVL keeps its geometry and solver arrays in common blocks for the whole
program run. Some of them are not cleared when a new file is loaded, so a
result can depend on what was loaded before. VOLAR builds each model from
its files alone, so its result is the one AVL gives when the file is the
first one loaded. The one exception is `LOAD` in the keystrokes of `volar
replay`, which repeats AVL's session with what it keeps.

## Control data after a second `LOAD` (T266)

MAKESURF and SDUPL set a strip's hinge axis (`VHINGE`) and its elements'
deflection factors (`DCONTROL`) only for the control variables declared so
far in the file. A surface built before a control variable is declared
keeps that variable's data from the previously loaded file.

Recorded in `tests/data/secondload` (both files have the same wing and
stab; `a.avl` puts a control `flap` on the wing, `b.avl` a control
`elevator` on the stab, declared after the wing is built):

| Session | CLtot | CDind | Cmtot | CXtot | e |
|---|---|---|---|---|---|
| `LOAD b.avl` alone | 0.43932 | 0.0108143 | -0.62800 | 0.01219 | 0.5118 |
| `LOAD a.avl`, then `LOAD b.avl` | 0.88904 | 0.0248241 | -0.47456 | 0.02174 | 0.8767 |
| VOLAR with `b.avl` | 0.43932 | 0.0108143 | -0.62800 | 0.01219 | 0.5118 |

All at alpha 3 degrees with the elevator at 10 degrees (OPER `X`, then
`FT`). In the two-load session the elevator also deflects the wing as
a's flap, so the lift doubles. `crates/volar-aero/tests/second_load.rs`
replays the `b.avl` session through VOLAR's OPER and pins all three rows.
`volar replay a.avl` with `load b.avl` in the keystrokes gives the row of
the two loads (T2786).

The samples have it too. `bd.avl` declares its elevator after the wing, so
`bd` loaded after `plane`, whose first control is an aileron, prints CLd01
0.021375 for the elevator at zero deflection, against 0.008081 in a fresh
AVL. The forces are the same as long as the elevator stays at zero, so
nothing in the listing gives it away.

`LOAD` also makes the new model's normals before it clears the design
changes OPER's `DE` made: a design change of the first model turns the
second one's sections where it has a design variable of the same number,
while its listings say 0. Quit and start AVL again for another model.
Nine sessions with a `LOAD` are recorded in `tests/data/loadcmd`.

## Design changes after the `O` menu (T3132)

OPER's `DE` sets design changes that `X` adds to the circulation. The
`O` menu's `S`, `CC`, `CW` and `CS` make the vortices' normals again
(`ENCALC`), and that puts the design changes of that moment in the normals
themselves. From then on `X` counts them twice, also when the item was
answered with a blank line and kept its value, and `DE` back to 0 takes only one of the two
away.

Recorded in `tests/data/designoptions` (`testdes-axis`, alpha 5 degrees):

| Session, step by step | CLtot | e |
|---|---|---|
| `DE`: Des1 2, Des3 -1.5, `X` | 0.40280 | 0.9928 |
| `O`, `S 0.25` (the value it has), `X` | 0.42606 | 0.9617 |
| `DE`: both 0, `X` | 0.40272 | 0.9927 |
| `O`, `S 0.7`, `X` | 0.37924 | 0.9425 |

The first and the last rows are right. `volar replay` and VOLAR's OPER
give all four, as AVL does. The influence matrix stays that of the first
normals meanwhile, also when `M` or `RE` moves the center of gravity
(`testdes-points`); at a new Mach number it is built from the turned ones and
the numbers change once more. VOLAR's own commands (`--design`, sweeps, the
VS Code extension) count a design change once. In AVL, change the `O` menu's
values before the design variables, or run one of the four items once more
after `DE` is back at 0.

## The off-body survey after `CW` (T3133)

The `O` menu's `CC`, `CS` and `Z` make OPER's off-body flow survey (`OB`)
build its matrices again. `CW`, the core size over the strip's width,
forgets to: the survey goes on with the old width, also after the next `X`,
until the points, the Mach number or another of those three change. Points
near the vortices then have velocities that don't belong to the solution's
cores. `volar replay` and VOLAR's OPER do the same
(`tests/data/offbody/bd-survey`). In AVL, answer `CC` with a blank line after
`CW`.

## The bodies' reference point after `MSET`, `CASE` and `CINI` (T3137)

AVL sets up a body's sources and doublets once, for the reference point of
the session's first `X`, and again only at a new Mach number, after `LOAD`, and
where OPER's `RE` moves the point. `CINI`, `MSET` and `CASE` move it without
that, and so does going to a run case with another `X_cg`: the body's part of
the rate derivatives is then about the old point. Recorded in
`tests/data/menuflags`, run case 1 after `CINI`, `MASS` and `MSET 0`:

| Session | bd `Cmq` | supra `Cmq` |
|---|---|---|
| solved once before | -12.079108 | -16.941260 |
| not solved before | -12.079592 | -16.942037 |

`volar replay` gives both, as AVL does. `volar derivs` sets the bodies up for the
case's own point, the second row. `volar modes` follows AVL's MODE through a
file's cases, so with an `X_cg` that differs from case to case the first case's
point stays, unless `--fresh` is given ([dynamics.md](dynamics.md#json)). `LOAD`
of the same file puts AVL right.

It matters little (T3843). bd2 and bdc are bd with its `X_cg` 0.5 inches farther
aft in each of seven run cases, 3 inches in the end. The largest change of an
eigenvalue against `--fresh`:

| `X_cg`, in | bd2 | bdc | Mode |
|---:|---:|---:|---|
| 3.5 | 0.00 % | 0.00 % | |
| 4 | 0.01 % | 0.01 % | spiral |
| 4.5 | 0.02 % | 0.02 % | spiral |
| 5 | 0.04 % | 0.04 % | short period |
| 5.5 | 0.05 % | 0.05 % | short period |
| 6 | 0.08 % | 0.08 % | short period |
| 6.5 | 0.27 % | 0.29 % | short period |

(`crates/volar-cli/tests/modes_fresh.rs::the_stale_point_moves_the_modes_little`).

## Solutions after `CPOM` (T2798)

OPER's `CPOM` solves a small panel system in each strip and keeps its
pivots in the array that holds the pivots of the factored influence matrix
(`IAPIV`, in `CPTHK` of `aoml.f`). AVL doesn't factor the influence matrix
again until the Mach number, the symmetry plane or the core sizes change,
so what it still solves for swaps the wrong rows from then on: each `X`
solves for the effect of the control and design variables (`GDCALC`). On
`plane`, `bd`, `supra` and `allegro` the pivots happen to be the same and
nothing changes; on others the results are wrong, without a message.

Recorded in `tests/data/cpoml/pivots`: OPER `X`, then `A A 3` and `X`
again, with and without a `CPOM` in between:

| Session | CLtot | CYtot | Cmtot | CDind | e |
|---|---|---|---|---|---|
| d81, AVL without `CPOM` | 0.86579 | 0.00000 | 0.03956 | 0.0161809 | 0.9759 |
| d81, AVL after `CPOM` | 0.86112 | -0.00155 | 0.03695 | 0.0160776 | 0.9699 |
| b737, AVL without `CPOM` | 0.67436 | 0.00000 | 0.00000 | 0.0161776 | 0.9256 |
| b737, AVL after `CPOM` | 0.67444 | 0.00000 | 0.00000 | 0.0161779 | 0.9255 |

The aircraft and the flow are symmetric, so d81's side force shows the
error by itself. VOLAR's replay of the sessions with `CPOM` gives the rows
without it. `crates/volar-cli/tests/replay.rs` pins the table. In AVL,
quit and start again after a `CPOM`, or run it last.
