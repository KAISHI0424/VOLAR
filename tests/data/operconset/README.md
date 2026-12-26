# OPER's variable commands (CONSET), recorded (T932)

Plain AVL 3.52 (`tools/build_avl.sh`) started as `avl supra` in
`reference/avl-3.52/runs` with the keystrokes in `supra-conset.keys`; the
`.log` is the terminal text:

```
cd reference/avl-3.52/runs
<repo>/tools/record_avl.sh supra <here>/supra-conset.keys <here>/supra-conset.log
```

OPER, then variable commands with the constraint key and value on the
line, with the key only (the value is asked for), with neither (the
constraint menu), with a key that names no constraint (the menu again),
with a value that is not a number (asked again) and with blank answers
(the constraint is kept), for alpha, beta, the rates and the controls.

`crates/volar-aero/tests/oper_conset.rs` replays it with `oper_session`.
