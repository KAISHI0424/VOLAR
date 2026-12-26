# The top-level MASS, recorded (T1547)

Plain AVL 3.52 (`tools/build_avl.sh`) started as `avl plane` in a copy
of `reference/avl-3.52/runs`, with the keystrokes in `plane-mass.keys`;
the `.log` is the terminal text:

```
cp -r reference/avl-3.52/runs /tmp/marec && cd /tmp/marec
GFORTRAN_UNBUFFERED_ALL=y xvfb-run -a <avl> plane < <here>/plane-mass.keys > <here>/plane-mass.log
```

`MASS supra.mass` ("Mass distribution read ...", MASSHO in supra's kg
and m, APPGET and APPSHO for plane's geometry in those units, the MSET
hint), `MSHO`, OPER `M` (the run case keeps plane.run's values, shown in
the new units), `MSET 0`, OPER `M` (supra's mass), `MASS missing.mass`
(open error), `MASS` asked with the last name and a blank answer (open
error again), `quit`. `crates/volar-cli/tests/replay.rs` replays it byte
for byte.

`bad.mass` is plane.mass with two rows AVL skips appended (one with `abc`
for a number, one `x`). `plane-badmass.keys` / `plane-badmass.log`
(T1548), recorded the same way with `bad.mass` in the folder: `MASS
bad.mass` prints MASGET's "* Bad data line" message for each (the line's
first 80 characters, padded), then reads the rest; `MSHO`, `quit`.

`plane-masswarn.keys` / `plane-masswarn.log` (T1549), recorded the same
way with the `.mass` files below in the folder: `MASS` and `MSHO` of
each. Each file is plane.mass with one change that gives a VOLAR warning
(or, for `unitcut.mass`, is cut without one) and no AVL message: `past.mass` (a second row with a number past column
128), `eleven.mass` (a row of eleven numbers), `short.mass` (a row of
only mass and x), `again.mass` (`g` set twice), `unitcut.mass` (a mass
unit name longer than 32 bytes, printed cut).

`plane-splitunit.keys` / `plane-splitunit.log` (T1550), recorded the same
way with `splitunit.mass` (a mass unit name cut inside `€`: AVL prints the
character's first byte), `latin.mass` (the same with the Latin-1 byte B0 for
each `€`) and `unitcut.mass` in the folder: `MASS` and `MSHO` of each, OPER's
`M` menu with their units (the derived names, such as the density's, cut at
32 bytes too), `MSET 0`, `S` into `split.run` and `latin.run` (kept here as
`plane-splitunit-split.run` and `plane-splitunit-latin.run`) and `X`.
`plane-splitstart.keys` / `plane-splitstart.log`: `splitunit.mass` beside
`plane.avl` as `plane.mass`, read at start-up.
