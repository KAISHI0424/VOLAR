# The top-level CASE, recorded (T1546)

Plain AVL 3.52 (`tools/build_avl.sh`) started as `avl plane` in a copy
of `reference/avl-3.52/runs` holding `machs.run` and `bad.run` from here
(copies of `tests/data/opermach/machs.run` and
`tests/data/operfile/bad.run`), with the keystrokes in `plane-case.keys`
and `plane-case-ask.keys`; the `.log` files are the terminal text:

```
cp -r reference/avl-3.52/runs /tmp/carec && cp machs.run bad.run /tmp/carec && cd /tmp/carec
<repo>/tools/record_avl.sh plane <here>/plane-case.keys <here>/plane-case.log
<repo>/tools/record_avl.sh plane <here>/plane-case-ask.keys <here>/plane-case-ask.log
```

`plane-case`: `CASE machs.run` (three cases, "Run cases read  ..." and
their titles), OPER and out, `CASE missing.run` (open error), `CASE
bad.run` (read error on line 2, no run case left: OPER shows 1/0), OPER
and out, `quit`.

`plane-case-ask`: `CASE` asks with the last name (`plane.run`), a blank
answer keeps it; `CASE` asked again, answered `machs.run`; `CASE` with a
blank answer reads `machs.run` again; OPER and out, `quit`.

`plane-norun` (T3219): after `CASE bad.run` left no run case, OPER at "case
1/0" solves (`X`, `a a 3`, `FT`, `M`) with the values the case before had, `-`
finds none to delete, `MODE` has none for `N`, and `LOAD` sets up the default
case instead of saying that the existing ones are used.

`plane-unset` (T3220): `+` after `CASE bad.run` makes a case 2/1 of zeros: no
variable has a constraint and its title is 40 NUL bytes. `X` says "Illegal
constraint index" for each variable before each of its 20 steps, which are all
NaN, also when only some have none; with every constraint set and `I` for the
NaN state it solves, and `XX` goes over the cases. Two things of AVL are left
out: with a state that is not NaN and one variable without a constraint, that
one's first step is an infinity or NaN by what the memory held, and `MODE`'s `N`
with the NaN state never ends (T3906; the case of zeros itself is skipped as
ill-posed).

`crates/volar-cli/tests/replay.rs` replays them byte for byte.
