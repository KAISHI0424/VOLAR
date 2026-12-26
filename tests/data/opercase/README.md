# OPER's run-case commands, recorded (T928)

Plain AVL 3.52 (`tools/build_avl.sh`) started as `avl supra` in
`reference/avl-3.52/runs` with the keystrokes in `supra-cases.keys`; the
`.log` is the terminal text:

```
cd reference/avl-3.52/runs
<repo>/tools/record_avl.sh supra <here>/supra-cases.keys <here>/supra-cases.log
```

OPER, then: `3`, `9` and `0` (limited to 5 and 1), `1.5` ("Invalid
command"), `2,3` (2), `2*4` (a repeat count: 4), `n` with `new title`, `n
arg title`, `l` (RUNSAV to the terminal), `+` (5/6), `-` six times (down
to 1/1, then "Cannot delete"), `n` with a blank answer (name kept), a
blank line out of OPER, one out of AVL.

`crates/volar-aero/tests/oper_cases.rs` replays it with `oper_session`.
