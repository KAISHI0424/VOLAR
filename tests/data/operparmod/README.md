# OPER's `M` command (PARMOD on OPER's run case), recorded (T893)

Plain AVL 3.52 (`tools/build_avl.sh`) started as `avl supra` in
`reference/avl-3.52/runs` with the keystrokes in `supra-oper.keys`; the
`.log` is the terminal text:

```
cd reference/avl-3.52/runs
<repo>/tools/record_avl.sh supra <here>/supra-oper.keys <here>/supra-oper.log
```

OPER, run case 3, `M`: `v 9`, `+` (copy as case 4 of 6), `x 2`, `-`
(deletes it; the list shows `4/5`, AVL keeps the index), `n oper case`
(names case 4), a blank line; OPER's menu for case 3 of 5; `M` again (the
list of case 3 with V = 9), blank lines out of PARMOD, OPER and AVL.

`crates/volar-dyn/tests/oper_parmod.rs` replays both `M` sessions.
`crates/volar-aero/tests/oper_m.rs` replays the whole OPER session with
`oper_session` (T937).
