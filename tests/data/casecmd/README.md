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

`crates/volar-cli/tests/replay.rs` replays both byte for byte.
