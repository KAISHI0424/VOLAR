# Run case parameters without a `.run` file (T983)

Plain AVL 3.52 (`tools/build_avl.sh`) started as `avl plane` in a folder
holding only copies of `reference/avl-3.52/runs/plane.avl` and
`plane.mass` (no `plane.run`, so AVL prints "Internal run case defaults
used" and RUNINI sets up one case after MASGET), with the keystrokes in
`plane-norun.keys`; the `.log` is the terminal text:

```
<repo>/tools/record_avl.sh plane <here>/plane-norun.keys <here>/plane-norun.log
```

OPER, `M` (PARMOD's list of the one run case), blank lines out of
PARMOD, OPER and AVL. `crates/volar-aero/tests/case_sys_inputs.rs` prints
`case_parameters`' list with `parameter_listing` and compares it with
the log byte for byte.

`plane-mset.keys` / `plane-mset.log` (T1148): the same folder, `MSET 0`
at the top level (MASPUT on the one run case: the CG moves to the mass
file's), then OPER `M`. `case_sys_inputs.rs` applies `put_mass` to
`startup_tables` and compares the listing byte for byte.

`plane-bad.run`, `plane-badrun.keys` / `plane-badrun.log` (T1149):
plane.avl and plane.mass with `plane-bad.run` as `plane.run` (beta's
constraint value is `zero`: "read error on line 6", "Internal run case
defaults used"), then OPER `M`. `case_sys_inputs.rs` compares
`startup_tables`' listing byte for byte.
