# OPER's X on a case without a `.run` file (T1150)

Plain AVL 3.52 (`tools/build_avl.sh`) started as `avl plane` in a folder
holding only copies of `reference/avl-3.52/runs/plane.avl` and
`plane.mass` ("Internal run case defaults used"), with the keystrokes in
`plane-norun-x.keys`; the `.log` is the terminal text:

```
<repo>/tools/record_avl.sh plane <here>/plane-norun-x.keys <here>/plane-norun-x.log
```

OPER, `M`, `v 20`, a blank line out of PARMOD, `X` (the all-zero default
case: alpha 0), `FT` to the screen, blank lines out of OPER, `quit`.
`crates/volar-aero/tests/oper_norun.rs` replays it from `startup_tables`.
