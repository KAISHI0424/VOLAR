# OPER's RE menu, recorded (T939)

Plain AVL 3.52 (`tools/build_avl.sh`) started as `avl bd` in
`reference/avl-3.52/runs` with the keystrokes in `bd-re.keys`; the `.log`
is the terminal text:

```
cd reference/avl-3.52/runs
<repo>/tools/record_avl.sh bd <here>/bd-re.keys <here>/bd-re.log
```

OPER, `RE`, then `s 120`; `c` asked, `3.5`; `b` asked, `abc` (asked
again on the same line), a blank line and `11` (list-directed: the blank
line is skipped); `x 3.1`; `x` asked, `3.2`; `z` asked, `-0.1`; `y`
asked, `0.05`; `cd 0.012`; `cd` asked, `,` (null: kept); `q` (not
recognized); a blank line back to OPER, `l` (the run cases), a blank line
out of OPER, `quit`.

`crates/volar-aero/tests/oper_ref.rs` replays it with `oper_session`.
