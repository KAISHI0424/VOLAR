# OPER's options reaching X, recorded (T970)

Plain AVL 3.52 (`tools/build_avl.sh`) started as `avl testdes` (no
`.run` file) in `reference/avl-3.52/runs`, with the keystrokes in
`testdes-z.keys`; the `.log` is the terminal text:

```
cd reference/avl-3.52/runs
<repo>/tools/record_avl.sh testdes <here>/testdes-z.keys <here>/testdes-z.log
```

OPER, `A A 3`, `O` with `Z`, `1`, `-0.5` (a ground plane at z = -0.5),
back to OPER, `X`, `FT`, then `O` with `CW 0.5`, back, `X`, a blank line
out of OPER, `quit`. Both `X` commands build a new setup ("Building ..."
lines), and the forces carry the ground plane (CLtot 0.26650).
`crates/volar-aero/tests/oper_options_x.rs` replays it with
`oper_session`.
