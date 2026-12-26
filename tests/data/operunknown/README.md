# OPER's unknown commands, recorded (T961)

Plain AVL 3.52 (`tools/build_avl.sh`) started as `avl plane` in
`reference/avl-3.52/runs` with the keystrokes in `plane-unknown.keys`; the
`.log` is the terminal text:

```
cd reference/avl-3.52/runs
<repo>/tools/record_avl.sh plane <here>/plane-unknown.keys <here>/plane-unknown.log
```

OPER, then `zz`, `c 3` and `c1x` (not `C1`: `TRMSET` takes the two
characters after `C`), each "* Option not recognized" and the menu; a
blank line out of OPER, `quit`.

`crates/volar-aero/tests/oper_i.rs` replays it with `oper_session`.
