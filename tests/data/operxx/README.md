# OPER's XX, recorded (T964)

Plain AVL 3.52 (`tools/build_avl.sh`) started as `avl plane` in
`reference/avl-3.52/runs` with the keystrokes in `plane-xx.keys`; the
`.log` is the terminal text:

```
cd reference/avl-3.52/runs
<repo>/tools/record_avl.sh plane <here>/plane-xx.keys <here>/plane-xx.log
```

OPER: case 1 named `one`; `+` adds case 2 (`two`, alpha trimmed to
CL 3); `+` adds case 3 (`three`, beta also set by alpha, so beta and
alpha share a constraint); back to case 1, `XX`, `L`, a blank line out of
OPER, `quit`.

AVL executes cases 1 and 2 (both FT listings show case 1's title, as
`RTITLE(IRUN)` is printed) and prints the shared-constraint message for
case 3. `crates/volar-aero/tests/oper_xx.rs` replays it with
`oper_session`, apart from round-off numbers, and checks the `L` listing
of the stored values.
