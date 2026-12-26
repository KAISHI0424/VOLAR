# MODE's N for a case without a `.run` file (T1147)

Plain AVL 3.52 (`tools/build_avl.sh`) started as `avl plane` in a folder
holding only copies of `reference/avl-3.52/runs/plane.avl` and
`plane.mass` (AVL prints "Internal run case defaults used"; RUNINI's one
case takes the mass file's mass, inertia, gravity and density), with
the keystrokes in `plane-norun-n.keys`; the `.log` is the terminal text:

```
<repo>/tools/record_avl.sh plane <here>/plane-norun-n.keys <here>/plane-norun-n.log
```

OPER, `M`, `v 20` (the default case has V 0), blank lines out of PARMOD
and OPER, MODE, `N` (EXEC from alpha 0: one zero step; the eight modes
at alpha 0, V 20), blank line, `quit`. `crates/volar-aero/tests/mode_norun.rs`
replays it from `startup_tables`.
