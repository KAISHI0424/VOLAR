# OPER's C1 and C2 menus (TRMSET), recorded (T934, T935)

Plain AVL 3.52 (`tools/build_avl.sh`) started as `avl supra` in
`reference/avl-3.52/runs` with the keystrokes in `supra-trim.keys`; the
`.log` is the terminal text:

```
cd reference/avl-3.52/runs
<repo>/tools/record_avl.sh supra <here>/supra-trim.keys <here>/supra-trim.log
```

OPER, then `C1` (level or banked flight) on case 1: `b 30`, `c 0.8`,
`v 20`, `m 50`, `d 1.1`, `g 9.7`; `r` and `l` (refused in C1); `x 3.1`,
`y 0`, `z 0.2`, `p 0.02`; `b 95` (refused, asked: `abc` asks again,
then `20`); `c -1` (refused, a blank answer keeps -1 and is refused
again, then `0.7`); `v` (asked: `25`); `bb 10` (every case); `q`
(unrecognized); `9` (not defined); `2` (case 2, set up again); `+`; `-`;
`n` (asked: `trim case`); `n other name`; a blank line back to OPER.
Then `C2` (looping flight) on case 3: `r 300`, `l 2`, `b 10` (not used
in C2), `c 1.0`, `v 30`, `mm 40` (every case), `3` (case 3 set up
again), a blank line back to OPER, `l` (the run cases), a blank line
out of OPER, `quit`.

`crates/volar-aero/tests/oper_trim.rs` replays it with `oper_session`.
