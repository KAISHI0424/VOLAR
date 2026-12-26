# OPER's RE X on bd, recorded (T975)

Plain AVL 3.52 (`tools/build_avl.sh`) started as `avl bd` in
`reference/avl-3.52/runs`, with the keystrokes in `bd-rebody.keys`; the
`.log` is the terminal text:

```
cd reference/avl-3.52/runs
<repo>/tools/record_avl.sh bd <here>/bd-rebody.keys <here>/bd-rebody.log
```

OPER, `X`, `ST`; `RE` with `X 3.0` (`LSRD` false), `X` (the two
source+doublet lines: the bodies' setup is built about x = 3.0), `ST`;
`M` with `X 3.5` (no flag reset: the bodies' setup stays at 3.0, AVL's
stale-setup quirk), `X`, `ST`; a blank line out of OPER, `quit`. The
three ST listings give Cmq -12.192474, -12.582315 and -12.099494.
`crates/volar-aero/tests/oper_re_body.rs` replays it with `oper_session`.
