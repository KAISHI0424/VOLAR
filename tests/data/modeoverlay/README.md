# MODE's `D` command (eigenvalue overlay), recorded (T899)

Plain AVL 3.52 (`tools/build_avl.sh`) started as `avl plane` in
`reference/avl-3.52/runs` with the keystrokes in `plane-overlay.keys`; the
`.log` is the terminal text:

```
cd reference/avl-3.52/runs
<repo>/tools/record_avl.sh plane <here>/plane-overlay.keys <here>/plane-overlay.log
```

Seven `D` commands: the default name (`plane.eig`, enabled), off, this
folder's `bad.eig` (a value that is not a number: "File READ error"), a
missing file ("File OPEN error"), a blank answer (the last name is kept:
OPEN error again), `supra.eig` (enabled), off.

`bad.eig` holds three header lines, one good eigenvalue and a bad line.
`crates/volar-dyn/tests/mode_overlay.rs` replays the session.
