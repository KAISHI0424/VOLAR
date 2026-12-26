# OPER's XX past a failed trim, recorded (T977)

Plain AVL 3.52 (`tools/build_avl.sh`) started as `avl plane` in a copy
of `reference/avl-3.52/runs`, with the keystrokes in
`plane-xxfail.keys`; the `.log` is the terminal text:

```
<repo>/tools/record_avl.sh plane <here>/plane-xxfail.keys <here>/plane-xxfail.log
```

OPER: case 1 named `one`; `+` adds case 2 (`two`, alpha trimmed to
CL 6, which the wing cannot reach); `+` adds case 3 (`three`, alpha 2);
back to case 1, `XX`, `L`, a blank line out of OPER, `quit`.

AVL executes case 1, prints case 2's three steps and "Cannot trim.
Alpha too large.  a =   99.601578818148298" (case 2 starts from case
1's state), then executes case 3 from the state case 2 left. The FT
listings show case 1's title. `crates/volar-aero/tests/oper_xx_fail.rs`
replays it with `oper_session`.
