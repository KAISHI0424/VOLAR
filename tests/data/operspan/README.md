# OPER's O menu S reaching X, recorded (T971)

Plain AVL 3.52 (`tools/build_avl.sh`) started as `avl supra` in
`reference/avl-3.52/runs`, with the keystrokes in `supra-s.keys`; the
`.log` is the terminal text:

```
cd reference/avl-3.52/runs
<repo>/tools/record_avl.sh supra <here>/supra-s.keys <here>/supra-s.log
```

OPER, `O` with `S 0.5` (the spanwise axis at half chord; AVL runs
`ENCALC` again), back to OPER, `X`, `FS` to the screen, a blank line out
of OPER, `quit`. `crates/volar-aero/tests/oper_span_axis.rs` replays it
with `oper_session`; the C.P. of the 12 strips whose loads print as zero
(round-off over round-off) is masked on both sides.
