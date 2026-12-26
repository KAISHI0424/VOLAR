# OPER's X, recorded (T960)

Plain AVL 3.52 (`tools/build_avl.sh`) started as `avl plane` in
`reference/avl-3.52/runs` with the keystrokes in `plane-x.keys`; the
`.log` is the terminal text:

```
cd reference/avl-3.52/runs
<repo>/tools/record_avl.sh plane <here>/plane-x.keys <here>/plane-x.log
```

OPER, `X` on run case 1 (CL 0.39051 by alpha, trimmed by the elevator:
the setup messages, three steps, FT); `O` with `p t t` (totals and
surfaces printed); `+` (case 2, a copy) and `a a 4`; `X` (one step, FT
and FN); a blank line out of OPER, `quit`.

`crates/volar-aero/tests/oper_x.rs` replays it with `oper_session`.
